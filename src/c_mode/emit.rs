//! The lines of the C of a function as a tree of blocks, and the values
//! of C that the code of a value hands on. A value can read a local that a
//! later line changes, like `p.x` in front of a call that changes `p`. Such
//! a value is put in a C local of its own at the place it was read.

use std::{collections::HashSet, mem::take, rc::Rc};

use super::{
    declared::declare_late,
    moves::forward_moves,
    names::Names,
    once::{GIVEN, fold, is_call, is_cast, is_deref},
    parens::trim,
    zeros::drop_unread_zeros,
};
use crate::typed::Type;

/// What a line changes.
#[derive(Clone, Default)]
pub(super) struct Effect {
    /// The locals of Hilen the line gives a new value.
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

/// A C local that holds what a call gives or what a place holds, and the
/// call or the place.
#[derive(Clone)]
pub(super) struct Given {
    pub(super) name: String,
    pub(super) value: String,
    /// The C local a call of a method that changes its struct changes.
    pub(super) changes: Option<String>,
    /// What the name of the local is made from, when it is named again.
    pub(super) base: String,
    /// The C type the value is cast to where it goes, for a lookup of an
    /// element that gives a `void *`.
    pub(super) cast: Option<String>,
    /// The call only reads, like the lookup of an element to read it. It
    /// changes nothing whose address it gets.
    pub(super) lookup: bool,
}

pub(super) enum Node {
    Line {
        text: String,
        effect: Effect,
        /// The line of the source it stands for, None for a line hilen
        /// writes on its own.
        mark: Option<usize>,
        /// The line declares a local of a call, see `once`.
        given: Option<Given>,
    },
    /// A statement with blocks, like an `if` and its `else`: each head with
    /// the lines of its block.
    Nest {
        arms: Vec<(String, Vec<Self>)>,
        effect: Effect,
        mark: Option<usize>,
        /// The line of the source its last `}` stands for.
        end: Option<usize>,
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
    /// The locals of Hilen the text reads.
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

    /// The text names a C local or a field of one, also behind a pointer
    /// like `self->x`, so `&` takes its address.
    pub(super) fn is_place(&self) -> bool {
        // A name in capitals is a constant of C, like `INT64_MIN`, and so
        // are the words of C23 for a value.
        let constant = ["true", "false", "nullptr"].contains(&self.text.as_str())
            || self.text.chars().all(|letter| {
                letter.is_ascii_uppercase() || letter.is_ascii_digit() || letter == '_'
            });
        if constant {
            return false;
        }
        let path = match self.text.split_once("->") {
            Some((pointer, rest)) if is_name(pointer) => rest,
            Some(_) => return false,
            None => self.text.as_str(),
        };
        let mut parts = path.split('.');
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
    /// A loop of C, whose `break` and `continue` are the ones of C. Inside
    /// a `switch`, which takes the `break` of C for itself, `break` goes to
    /// `exit`, a label behind the loop made when one needs it.
    Plain { exit: Option<String> },
    /// A counting loop: `continue` goes to its label, the step behind the
    /// body. `break` goes where the one of a plain loop goes.
    Count {
        next: String,
        used: bool,
        exit: Option<String>,
    },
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
    pub(super) drop_exit: Option<bool>,
    /// The C name of each local.
    pub(super) locals: Vec<String>,
    pub(super) types: Vec<Type>,
    /// Whether the function drops each local when it leaves.
    pub(super) owned: Vec<bool>,
    /// Whether each local reads a value where it stays.
    pub(super) lent: Vec<bool>,
    /// Whether each local is a `TextView`: a text parameter the function
    /// only reads, or a local of `quoted`.
    pub(super) views: Vec<bool>,
    /// Whether each local holds a text in quotes its whole life.
    pub(super) quoted: Vec<bool>,
    pub(super) atomics: Vec<Option<Type>>,
    /// The C names of the pure functions, see `pure`.
    pub(super) pure: Rc<HashSet<String>>,
    pub(super) result: Type,
    pub(super) names: Names,
    /// The blocks being written, the innermost last.
    blocks: Vec<Vec<Node>>,
    pub(super) drains: Vec<(Type, String, String)>,
    /// The values that are computed and wait for the code that uses
    /// them. A way out of the function drops them.
    pub(super) waiting: Vec<(Type, String)>,
    /// The heaps a loop or a call works inside now.
    pub(super) holds: Vec<String>,
    pub(super) loops: Vec<Loop>,
    /// How many loops stand around each `switch` the code is in, the
    /// innermost last.
    pub(super) switches: Vec<usize>,
    /// The line of the source the lines of C written now stand for, the
    /// line of the statement written now. None for the lines hilen writes
    /// on its own in front of the first statement.
    pub(super) mark: Option<usize>,
    /// The C name and the C type of each local declared at the top of the
    /// function, which `declare_late` can move down.
    pub(super) declared: Vec<(String, String)>,
    /// The lines that give a dropped local its zero again.
    pub(super) zeros: Vec<String>,
    /// The mark of each block `open` started, given back by its `close`:
    /// the code behind a block, like the head of an `if`, stands for the
    /// statement around the block.
    outer: Vec<Option<usize>>,
}

impl Frame {
    pub(super) fn new(names: Names, function: usize) -> Self {
        Self {
            function,
            drop_exit: None,
            locals: Vec::new(),
            types: Vec::new(),
            owned: Vec::new(),
            lent: Vec::new(),
            views: Vec::new(),
            quoted: Vec::new(),
            atomics: Vec::new(),
            pure: Rc::default(),
            result: Type::Unit,
            names,
            blocks: vec![Vec::new()],
            drains: Vec::new(),
            waiting: Vec::new(),
            holds: Vec::new(),
            loops: Vec::new(),
            switches: Vec::new(),
            mark: None,
            declared: Vec::new(),
            zeros: Vec::new(),
            outer: Vec::new(),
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
        self.push(Node::Line {
            text: text.into(),
            effect,
            mark: self.mark,
            given: None,
        });
    }

    /// A new C local of the type `c_type` that holds what the call `call`
    /// gives. The call goes back into the line that reads the local when
    /// the function is done, where it can, see `once`.
    pub(super) fn given(&mut self, c_type: &str, call: &str) -> CExpr {
        let name = self.names.local(GIVEN);
        self.push(Node::Line {
            text: format!("{} = {call};", declare(c_type, &name)),
            effect: Effect {
                writes: Vec::new(),
                memory: true,
            },
            mark: self.mark,
            given: Some(Given {
                name: name.clone(),
                value: call.to_string(),
                changes: None,
                base: GIVEN.to_string(),
                cast: None,
                lookup: false,
            }),
        });
        CExpr::fixed(name)
    }

    /// Like `given`, for a call of a method that changes its struct in the
    /// C local `changes`. `effect` names the local of Hilen it is in.
    pub(super) fn given_changing(
        &mut self,
        c_type: &str,
        call: &str,
        changes: &str,
        effect: Effect,
    ) -> CExpr {
        let name = self.names.local(GIVEN);
        self.push(Node::Line {
            text: format!("{} = {call};", declare(c_type, &name)),
            effect,
            mark: self.mark,
            given: Some(Given {
                name: name.clone(),
                value: call.to_string(),
                changes: Some(changes.to_string()),
                base: GIVEN.to_string(),
                cast: None,
                lookup: false,
            }),
        });
        CExpr::fixed(name)
    }

    /// A new C local of the type `c_type` that holds `value`, named from
    /// `base`.
    pub(super) fn temp(&mut self, c_type: &str, base: &str, value: &str, memory: bool) -> CExpr {
        let name = self.names.local(base);
        // A call, a place, a cast or a read through a pointer goes into the
        // line that reads it where it can, see `once`.
        let foldable =
            is_call(value) || is_cast(value) || is_deref(value) || CExpr::fixed(value).is_place();
        let given = foldable.then(|| Given {
            name: name.clone(),
            value: value.to_string(),
            changes: None,
            base: base.to_string(),
            cast: None,
            lookup: false,
        });
        self.push(Node::Line {
            text: format!("{} = {value};", declare(c_type, &name)),
            effect: Effect {
                writes: Vec::new(),
                memory,
            },
            mark: self.mark,
            given,
        });
        CExpr::fixed(name)
    }

    /// A C local of the pointer type `c_type` that holds the address of an
    /// element, which the call `call` gives as a `void *`. The call goes
    /// into the line that reads the local where it can, cast to `c_type`.
    /// `lookup` says the call only reads the list.
    pub(super) fn element(&mut self, c_type: &str, base: &str, call: &str, lookup: bool) -> CExpr {
        let name = self.names.local(base);
        self.push(Node::Line {
            text: format!("{} = {call};", declare(c_type, &name)),
            effect: Effect::default(),
            mark: self.mark,
            given: Some(Given {
                name: name.clone(),
                value: call.to_string(),
                changes: None,
                base: base.to_string(),
                cast: Some(c_type.to_string()),
                lookup,
            }),
        });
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
        self.outer.push(self.mark);
        self.blocks.push(Vec::new());
    }

    /// Ends the block `open` started and gives its lines. The lines behind
    /// it stand for the statement around it again.
    pub(super) fn close(&mut self) -> Vec<Node> {
        if let Some(mark) = self.outer.pop() {
            self.mark = mark;
        }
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
        self.push(Node::Nest {
            arms,
            effect,
            mark: self.mark,
            end: None,
        });
    }

    /// The lines of the function, when its body is done.
    pub(super) fn done(&mut self) -> Vec<Node> {
        let mut nodes = take(&mut self.blocks).into_iter().flatten().collect();
        let pointers: Vec<String> = self
            .locals
            .iter()
            .filter_map(|local| local.strip_prefix("(*")?.strip_suffix(')'))
            .map(str::to_string)
            .collect();
        fold(&mut nodes, &mut self.names, &pointers, &self.pure);
        forward_moves(&mut nodes);
        drop_unread_zeros(&mut nodes, &self.zeros);
        declare_late(&mut nodes, &self.declared);
        trim(&mut nodes);
        nodes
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
        self.settle_into(held, None)
    }

    pub(super) fn settle_parts(&mut self, held: Vec<Held>) -> (CExpr, Vec<String>) {
        let mut whole = CExpr::none();
        let texts = self.settle_into(held, Some(&mut whole));
        (whole, texts)
    }

    fn settle_into(&mut self, held: Vec<Held>, mut whole: Option<&mut CExpr>) -> Vec<String> {
        let mut texts = vec![String::new(); held.len()];
        for (index, held) in held.into_iter().enumerate().rev() {
            let changed = self.changed_since(&held);
            if !changed {
                if let Some(value) = &mut whole {
                    value.reads.extend(held.expr.reads);
                    value.memory |= held.expr.memory;
                }
                texts[index] = held.expr.text;
                continue;
            }
            let name = self.names.local("held");
            let line = Node::Line {
                text: format!("{} = {};", declare(&held.c_type, &name), held.expr.text),
                effect: Effect::default(),
                mark: self.mark,
                given: None,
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

    /// The label a `break` inside a `switch` jumps to, behind its loop.
    pub(super) fn exit_label(&mut self, exit: Option<String>) {
        if let Some(exit) = exit {
            self.line(format!("{exit}: ;"));
        }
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

/// A field path behind a value, like `.x`. A value read through its
/// address, like the `(*self)` of a method that changes its struct, takes
/// it with `->`.
pub(super) fn member(base: &str, path: &str) -> String {
    let pointer = base
        .strip_prefix("(*")
        .and_then(|inner| inner.strip_suffix(')'));
    match (pointer, path.strip_prefix('.')) {
        (Some(pointer), Some(rest)) if is_name(pointer) => format!("{pointer}->{rest}"),
        _ => format!("{base}{path}"),
    }
}

/// The address of a place, `self` for the `(*self)` of a method that
/// changes its struct.
pub(super) fn address_of(place: &str) -> String {
    match place
        .strip_prefix("(*")
        .and_then(|inner| inner.strip_suffix(')'))
    {
        Some(pointer) if is_name(pointer) => pointer.to_string(),
        _ => format!("&{place}"),
    }
}

fn is_name(text: &str) -> bool {
    !text.is_empty()
        && text
            .chars()
            .all(|letter| letter.is_ascii_alphanumeric() || letter == '_')
}

/// A C declaration of `name` of the type `c_type`, like `double x` or
/// `Text *name`.
pub(super) fn declare(c_type: &str, name: &str) -> String {
    if c_type.ends_with('*') {
        format!("{c_type}{name}")
    } else {
        format!("{c_type} {name}")
    }
}

/// The text of the C being written, with the line of the source each
/// marked line stands for. A line of code that stands for no line of the
/// source is apart. A line that is neither, like the `}` of a block, goes
/// with the line above it.
#[derive(Default)]
pub(super) struct Out {
    text: String,
    line: usize,
    marks: Vec<(usize, usize)>,
    apart: Vec<usize>,
}

impl Out {
    pub(super) fn text(&self) -> &str {
        &self.text
    }

    pub(super) fn append(&mut self, other: Self) {
        let offset = self.line;
        self.text.push_str(&other.text);
        self.marks.extend(
            other
                .marks
                .into_iter()
                .map(|(source, line)| (source, offset + line)),
        );
        self.apart
            .extend(other.apart.into_iter().map(|line| offset + line));
        self.line += other.line;
    }

    pub(super) fn line(&mut self, text: &str) {
        self.text.push_str(text);
        self.text.push('\n');
        self.line += 1;
    }

    /// An empty line between 2 parts of the C.
    pub(super) fn gap(&mut self) {
        self.line("");
    }

    /// A line that stands for the line `source` of the source.
    pub(super) fn marked(&mut self, text: &str, source: usize) {
        self.mark(Some(source));
        self.line(text);
    }

    /// The line the next text goes on, from 0.
    pub(super) fn at(&self) -> usize {
        self.line
    }

    fn mark(&mut self, mark: Option<usize>) {
        if let Some(source) = mark {
            self.marks.push((source, self.line));
        }
    }

    /// Marks the line written next, apart when it stands for no line of
    /// the source.
    fn mark_or_apart(&mut self, mark: Option<usize>) {
        match mark {
            Some(source) => self.marks.push((source, self.line)),
            None => self.apart.push(self.line),
        }
    }

    /// Writes nodes `depth` blocks deep.
    pub(super) fn nodes(&mut self, nodes: &[Node], depth: usize) {
        let pad = "    ".repeat(depth);
        for node in nodes {
            match node {
                Node::Line { text, mark, .. } => {
                    self.mark_or_apart(*mark);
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
                Node::Nest {
                    arms, mark, end, ..
                } => {
                    self.mark_or_apart(*mark);
                    self.arms(arms, depth, *end);
                }
            }
        }
    }

    fn arms(&mut self, arms: &[(String, Vec<Node>)], depth: usize, end: Option<usize>) {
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
        self.mark(end);
        self.line(&format!("{pad}}}"));
    }

    /// The text, the marks, each a line of the source from 1 and a line
    /// of the text from 0, and the lines apart, from 0.
    pub(super) fn done(self) -> (String, Vec<(usize, usize)>, Vec<usize>) {
        (self.text, self.marks, self.apart)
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
