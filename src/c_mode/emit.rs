//! The lines of the C of a function as a tree of blocks, and the values
//! of C that the code of a value hands on. A value can read a local that a
//! later line changes, like `p.x` in front of a call that changes `p`. Such
//! a value is put in a C local of its own at the place it was read.

use std::mem::take;

use super::names::Names;
use crate::typed::Type;

/// What a line changes.
#[derive(Clone, Default)]
pub(super) struct Effect {
    /// The locals of Math the line gives a new value.
    pub(super) writes: Vec<usize>,
    /// The line runs code that can change the memory of a list or a heap.
    pub(super) memory: bool,
}

impl Effect {
    fn add(&mut self, other: &Self) {
        self.writes.extend(&other.writes);
        self.memory |= other.memory;
    }
}

pub(super) enum Node {
    Line {
        text: String,
        effect: Effect,
        mark: Option<usize>,
    },
    /// A statement with blocks, like an `if` and its `else`: each head with
    /// the lines of its block.
    Nest {
        arms: Vec<(String, Vec<Self>)>,
        effect: Effect,
        mark: Option<usize>,
    },
}

impl Node {
    fn effect(&self) -> &Effect {
        match self {
            Self::Line { effect, .. } | Self::Nest { effect, .. } => effect,
        }
    }
}

/// A value of C: its text, and what it reads, which a later line can
/// change.
#[derive(Clone)]
pub(super) struct CExpr {
    pub(super) text: String,
    /// The locals of Math the text reads.
    pub(super) reads: Vec<usize>,
    /// The text reads the memory of a list or a heap.
    pub(super) memory: bool,
}

impl CExpr {
    /// A value no later line changes, like a number or a C local of its
    /// own.
    pub(super) fn fixed(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            reads: Vec::new(),
            memory: false,
        }
    }

    /// No value, what a call gives that gives none.
    pub(super) fn none() -> Self {
        Self::fixed("")
    }

    /// The same reads with another text, like a field of the value.
    pub(super) fn with(&self, text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            reads: self.reads.clone(),
            memory: self.memory,
        }
    }

    /// The text of 2 values joined, which reads what both read.
    pub(super) fn join(&self, other: &Self, text: impl Into<String>) -> Self {
        let mut reads = self.reads.clone();
        reads.extend(&other.reads);
        Self {
            text: text.into(),
            reads,
            memory: self.memory || other.memory,
        }
    }

    /// The text names a C local or a field of one, so `&` takes its
    /// address.
    pub(super) fn is_place(&self) -> bool {
        // A name in capitals is a constant of C, like `INT64_MIN`.
        let constant = self
            .text
            .chars()
            .all(|letter| letter.is_ascii_uppercase() || letter.is_ascii_digit() || letter == '_');
        if constant {
            return false;
        }
        let mut parts = self.text.split('.');
        parts.all(|part| {
            !part.is_empty()
                && part
                    .chars()
                    .all(|letter| letter.is_alphanumeric() || letter == '_')
                && !part.starts_with(|first: char| first.is_ascii_digit())
        })
    }
}

/// A value that waits while the values behind it are computed, with the
/// place in its block where it was read.
pub(super) struct Held {
    expr: CExpr,
    at: usize,
    c_type: String,
}

/// The innermost loop around the code, which says where `break` and
/// `continue` go.
pub(super) enum Loop {
    /// A loop of C, whose `break` and `continue` are the ones of C.
    Plain,
    /// A counting loop: `continue` goes to its label, the step behind the
    /// body.
    Count { next: String, used: bool },
    /// A loop the checker wrote out, 1 block for each element.
    Unrolled {
        next: String,
        next_used: bool,
        done: String,
        done_used: bool,
    },
}

/// The function whose C is written now.
pub(super) struct Frame {
    /// The place of the function in the program.
    pub(super) function: usize,
    /// The C name of each local.
    pub(super) locals: Vec<String>,
    pub(super) types: Vec<Type>,
    /// Whether the function drops each local when it leaves.
    pub(super) owned: Vec<bool>,
    /// Whether each local reads a value where it stays.
    pub(super) lent: Vec<bool>,
    pub(super) changing: bool,
    pub(super) result: Type,
    pub(super) names: Names,
    /// The blocks being written, the innermost last.
    blocks: Vec<Vec<Node>>,
    /// The values that are computed and wait for the code that uses
    /// them. A way out of the function drops them.
    pub(super) waiting: Vec<(Type, String)>,
    /// The heaps a loop or a call works inside now.
    pub(super) holds: Vec<String>,
    pub(super) loops: Vec<Loop>,
    /// The line of the source the next line of C stands for.
    pub(super) mark: Option<usize>,
}

impl Frame {
    pub(super) fn new(names: Names, function: usize) -> Self {
        Self {
            function,
            locals: Vec::new(),
            types: Vec::new(),
            owned: Vec::new(),
            lent: Vec::new(),
            changing: false,
            result: Type::Unit,
            names,
            blocks: vec![Vec::new()],
            waiting: Vec::new(),
            holds: Vec::new(),
            loops: Vec::new(),
            mark: None,
        }
    }

    fn push(&mut self, node: Node) {
        if let Some(block) = self.blocks.last_mut() {
            block.push(node);
        }
    }

    /// A line that changes nothing a value reads.
    pub(super) fn line(&mut self, text: impl Into<String>) {
        self.line_with(text, Effect::default());
    }

    /// A line that runs code, which can change memory.
    pub(super) fn call(&mut self, text: impl Into<String>) {
        self.line_with(
            text,
            Effect {
                writes: Vec::new(),
                memory: true,
            },
        );
    }

    /// A line that gives the local `local` a new value.
    pub(super) fn assign(&mut self, local: usize, text: impl Into<String>) {
        self.line_with(
            text,
            Effect {
                writes: vec![local],
                memory: true,
            },
        );
    }

    pub(super) fn line_with(&mut self, text: impl Into<String>, effect: Effect) {
        let mark = self.mark.take();
        self.push(Node::Line {
            text: text.into(),
            effect,
            mark,
        });
    }

    /// A new C local of the type `c_type` that holds `value`, named from
    /// `base`.
    pub(super) fn temp(&mut self, c_type: &str, base: &str, value: &str, memory: bool) -> CExpr {
        let name = self.names.local(base);
        self.line_with(
            format!("{} = {value};", declare(c_type, &name)),
            Effect {
                writes: Vec::new(),
                memory,
            },
        );
        CExpr::fixed(name)
    }

    /// A new C local of the type `c_type` with no value yet, named from
    /// `base`.
    pub(super) fn slot(&mut self, c_type: &str, base: &str, zero: &str) -> String {
        let name = self.names.local(base);
        self.line(format!("{} = {zero};", declare(c_type, &name)));
        name
    }

    /// Lines written apart, put into the block being written.
    pub(super) fn extend(&mut self, nodes: Vec<Node>) {
        if let Some(block) = self.blocks.last_mut() {
            block.extend(nodes);
        }
    }

    /// Starts a block of its own, like the block of an `if`.
    pub(super) fn open(&mut self) {
        self.blocks.push(Vec::new());
    }

    /// Ends the block `open` started and gives its lines.
    pub(super) fn close(&mut self) -> Vec<Node> {
        self.blocks.pop().unwrap_or_default()
    }

    /// A statement with blocks, like an `if` and its `else`.
    pub(super) fn nest(&mut self, arms: Vec<(String, Vec<Node>)>) {
        let mut effect = Effect::default();
        for (_, nodes) in &arms {
            for node in nodes {
                effect.add(node.effect());
            }
        }
        let mark = self.mark.take();
        self.push(Node::Nest { arms, effect, mark });
    }

    /// The lines of the function, when its body is done.
    pub(super) fn done(&mut self) -> Vec<Node> {
        take(&mut self.blocks).into_iter().flatten().collect()
    }

    /// A value read now that waits for the values behind it.
    pub(super) fn hold(&self, expr: CExpr, c_type: String) -> Held {
        let at = self.blocks.last().map_or(0, Vec::len);
        Held { expr, at, c_type }
    }

    /// The text of each value that waited, in their order. A value whose
    /// reads a later line changed gets a C local of its own where it was
    /// read.
    pub(super) fn settle(&mut self, held: Vec<Held>) -> Vec<String> {
        let mut texts = vec![String::new(); held.len()];
        for (index, held) in held.into_iter().enumerate().rev() {
            let changed = self.changed_since(&held);
            if !changed {
                texts[index] = held.expr.text;
                continue;
            }
            let name = self.names.local("held");
            let line = Node::Line {
                text: format!("{} = {};", declare(&held.c_type, &name), held.expr.text),
                effect: Effect::default(),
                mark: None,
            };
            if let Some(block) = self.blocks.last_mut() {
                let at = held.at.min(block.len());
                block.insert(at, line);
            }
            texts[index] = name;
        }
        texts
    }

    /// The text of 1 value that waited.
    pub(super) fn settle_one(&mut self, held: Held) -> String {
        self.settle(vec![held]).pop().unwrap_or_default()
    }

    /// The text of a value that waited, read now. It can be read again
    /// later, which puts it in a C local of its own once more when a line
    /// in between changed what it reads.
    pub(super) fn now(&mut self, held: &Held) -> String {
        self.settle_one(Held {
            expr: held.expr.clone(),
            at: held.at,
            c_type: held.c_type.clone(),
        })
    }

    fn changed_since(&self, held: &Held) -> bool {
        if held.expr.reads.is_empty() && !held.expr.memory {
            return false;
        }
        let Some(block) = self.blocks.last() else {
            return false;
        };
        block.iter().skip(held.at).any(|node| {
            let effect = node.effect();
            (held.expr.memory && effect.memory)
                || effect
                    .writes
                    .iter()
                    .any(|local| held.expr.reads.contains(local))
        })
    }

    /// A label of its own for a `goto`.
    pub(super) fn label(&mut self, base: &str) -> String {
        self.names.fresh(base)
    }
}

/// The C type of the address of a value of the C type `c_type`.
pub(super) fn pointer(c_type: &str) -> String {
    if c_type.ends_with('*') {
        format!("{c_type}*")
    } else {
        format!("{c_type} *")
    }
}

/// A C declaration of `name` of the type `c_type`, like `double x` or
/// `math_rt_text *name`.
pub(super) fn declare(c_type: &str, name: &str) -> String {
    if c_type.ends_with('*') {
        format!("{c_type}{name}")
    } else {
        format!("{c_type} {name}")
    }
}

/// The text of the C being written, with the line of the source each
/// marked line stands for.
#[derive(Default)]
pub(super) struct Out {
    text: String,
    line: usize,
    marks: Vec<(usize, usize)>,
}

impl Out {
    pub(super) fn line(&mut self, text: &str) {
        self.text.push_str(text);
        self.text.push('\n');
        self.line += 1;
    }

    /// An empty line between 2 parts of the C.
    pub(super) fn gap(&mut self) {
        self.line("");
    }

    fn mark(&mut self, mark: Option<usize>) {
        if let Some(source) = mark {
            self.marks.push((source, self.line));
        }
    }

    /// Writes nodes `depth` blocks deep.
    pub(super) fn nodes(&mut self, nodes: &[Node], depth: usize) {
        let pad = "    ".repeat(depth);
        for node in nodes {
            match node {
                Node::Line { text, mark, .. } => {
                    self.mark(*mark);
                    if text.is_empty() {
                        self.line("");
                    } else if text.ends_with(':') || text.ends_with(": ;") {
                        // A label stands 1 level out, like in most C.
                        let out = "    ".repeat(depth.saturating_sub(1));
                        self.line(&format!("{out}{text}"));
                    } else {
                        self.line(&format!("{pad}{text}"));
                    }
                }
                Node::Nest { arms, mark, .. } => {
                    self.mark(*mark);
                    self.arms(arms, depth);
                }
            }
        }
    }

    fn arms(&mut self, arms: &[(String, Vec<Node>)], depth: usize) {
        let pad = "    ".repeat(depth);
        let mut flat = Vec::new();
        chain(arms, &mut flat);
        for (at, (head, nodes)) in flat.iter().enumerate() {
            let opening = match (at, head.is_empty()) {
                (0, true) => format!("{pad}{{"),
                (0, false) => format!("{pad}{head} {{"),
                _ => format!("{pad}}} {head} {{"),
            };
            self.line(&opening);
            self.nodes(nodes, depth + 1);
        }
        self.line(&format!("{pad}}}"));
    }

    /// The text and the marks: each a line of the source from 1 and a
    /// line of the text from 0.
    pub(super) fn done(self) -> (String, Vec<(usize, usize)>) {
        (self.text, self.marks)
    }
}

/// The arms of a statement with blocks, with an `else` that holds only an
/// `if` joined into an `else if`.
fn chain<'n>(arms: &'n [(String, Vec<Node>)], flat: &mut Vec<(String, &'n [Node])>) {
    for (head, nodes) in arms {
        if head == "else"
            && let [Node::Nest { arms: inner, .. }] = nodes.as_slice()
            && inner
                .first()
                .is_some_and(|(first, _)| first.starts_with("if "))
        {
            let start = flat.len();
            chain(inner, flat);
            flat[start].0 = format!("else {}", flat[start].0);
            continue;
        }
        flat.push((head.clone(), nodes));
    }
}
