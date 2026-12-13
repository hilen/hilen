//! The body of 1 function: its locals and the statements of its blocks.

use std::ops::Range;

use super::{
    RECEIVER, Signature, Tables,
    facts::Found,
    heap::takes_heap,
    known::nothing,
    lines::Line,
    numbers::{Reading, changed, to},
    template::Want,
};
use crate::{
    ast::{self, BinaryOp, Block, Body, ExprKind as Source, Statement},
    error::{Error, Pos, Unit},
    meta::Known,
    number::{common, fits},
    typed::{self, Builtin, Expr, ExprKind, Function, Place, Statement as Step, TextOp, Type},
};

/// How a local came to be, which says if it may change.
#[derive(Clone, Copy)]
pub(super) enum Kind {
    /// A name the body gave its first value. It can get a new one.
    Variable,
    Parameter,
    /// A parameter written as a heap. The function takes the heap and owns
    /// it.
    Taken,
    /// The struct of a method.
    SelfValue,
    /// The number of a method on a number type. The method gives no
    /// changed number back, so a change would look like one of the caller.
    NumberSelf,
    /// The counter of a `for`, which only the loop steps.
    Counter,
    /// The element of a `for .. in`, which only the loop sets.
    Element,
    /// A name for a part of a value that stays where it is, like the value
    /// a match arm binds in a value that is lent, with the local of that
    /// value. It cannot change, and a move of it moves out of that local.
    Lent(Option<usize>),
    /// A name for a value the checker knows, like the field of a loop
    /// over `info.fields`. The program holds nothing for it.
    Known,
}

pub(super) struct Local<'a> {
    pub(super) name: &'a str,
    pub(super) ty: Type,
    pub(super) kind: Kind,
    /// Where the name stands in the line that gave it its first value,
    /// for a name whose type that value alone told.
    pub(super) declared: Option<Pos>,
    /// The value of a name the checker knows.
    pub(super) known: Option<Known>,
}

/// The type the place of a call has.
#[derive(Clone, Copy)]
pub(super) struct Expected {
    pub(super) ty: Type,
    /// The place takes what the `Some` or the `Ok` of the call holds, the
    /// place of a value with a `?` behind it.
    pub(super) wrapped: bool,
}

pub(super) struct Scope<'a> {
    pub(super) tables: &'a Tables<'a>,
    pub(super) signature: &'a Signature<'a>,
    /// Every local of the function: the parameters, then each name the
    /// body has declared so far. In a method the first one is `self`.
    pub(super) locals: Vec<Local<'a>>,
    /// The locals a name can mean at this point, by their place in
    /// `locals`. The end of a block takes away what the block declared.
    pub(super) visible: Vec<usize>,
    /// Where the body first changes the struct of its method.
    pub(super) changes: Option<Pos>,
    /// The parameters the code changes, by their place in `locals`.
    pub(super) changed_params: Vec<usize>,
    /// The functions this code calls whose result is not known yet.
    pub(super) waits: Vec<usize>,
    /// The copies of templates this code needs that are not made yet.
    pub(super) wants: Vec<Want>,
    /// The unit whose names the code sees: the one of its text.
    pub(super) unit: Unit,
    /// The constant whose value the code is, by its place in the list. The
    /// value is put in at every use of the constant, so it has no locals of
    /// its own. None for the body of a function.
    pub(super) valued: Option<usize>,
    /// The constants whose values are read around this code, the outermost
    /// first. A value that needs one of them needs itself.
    pub(super) expanding: Vec<usize>,
    /// The type the place of the next value has, when it is known: the
    /// type of a parameter, a field or a name with its type written. A case
    /// with no enum in front of it, like `V4`, is a case of it.
    pub(super) hint: Option<Type>,
    /// The type a `?` wants of the value in front of it: what the `Some`
    /// or the `Ok` of that value holds.
    pub(super) wrapped: Option<Type>,
    /// What the place of the call that is read wants, which a template that
    /// has a type name only in what it gives takes its type from.
    pub(super) expected: Option<Expected>,
    /// The types the call that is read writes in `< >`, None for a `_`.
    pub(super) explicit: Option<Vec<Option<Type>>>,
    /// How many loops stand around the code, which `break` and `continue`
    /// need 1 of.
    pub(super) loops: usize,
    /// The code is the body of a function written in place, and the locals
    /// below this place belong to the code around it. The function has a
    /// copy of each one it uses, so it cannot change them.
    pub(super) floor: Option<usize>,
    /// The functions made for the function values of this code.
    pub(super) closures: Vec<Function>,
    /// The symbol of the function the code is the body of, or one for the
    /// constant whose value it is.
    pub(super) symbol: String,
    /// How many functions written in place the code had so far.
    pub(super) numbered: usize,
    /// What this read does with the numbers the code writes.
    pub(super) reading: Reading,
    /// What the `return`s of the body gave so far, when the head writes
    /// no type for them. None with no `return` yet.
    pub(super) returns: Option<Type>,
    /// The code is the body of a function made in place with its head
    /// written, where a `return` leaves that function: the type its head
    /// writes behind `->`, and what its `return`s gave so far.
    pub(super) lambda: Option<(Option<Type>, Option<Type>)>,
    /// What the code finds on its own, for explicit code.
    pub(super) found: Found,
    /// How many blocks stand around the code.
    pub(super) depth: usize,
    /// Where each block around the code starts in `visible`, the
    /// innermost last.
    pub(super) blocks: Vec<usize>,
    /// The body of each loop around the code, as its place in `blocks`.
    pub(super) loop_blocks: Vec<usize>,
    /// The locals the blocks read so far declare, which drop where the code
    /// leaves their block.
    pub(super) dropped: Vec<usize>,
    /// The parameters whose value the body moves, so the function takes
    /// them from the caller, by their places in the head.
    pub(super) took: Vec<usize>,
    /// The local of each parameter, by its place in the head.
    pub(super) param_locals: Vec<(usize, usize)>,
    /// Each `?` of the body, with its place and whether it stands behind
    /// an optional value.
    pub(super) tries: Vec<(Pos, bool)>,
    /// The locals whose value holds a heap and moved out, each with the
    /// place of its move. A local has no value from its move on, until it
    /// gets a new one.
    pub(super) moved: Vec<(usize, Pos)>,
    /// The parts of locals that moved out, like a field, each with its
    /// place among the parts of the local and the place of its move. The
    /// rest of the local stays, and only the whole of it drops.
    pub(super) parted: Vec<(usize, Range<usize>, Pos)>,
    /// A field is read, so its local is read only in part.
    pub(super) part_read: bool,
    /// The value that is read now is lent to a parameter that does not take
    /// it, so a value that holds a heap does not move.
    pub(super) lending: bool,
    /// The arrays of heaps the `for` loops around the code walk, each with
    /// its name as the code writes it.
    pub(super) walked: Vec<(Place, String)>,
    /// The lines that are read now, the innermost last, see `lines.rs`.
    pub(super) lines: Vec<Line>,
    /// The local of each value with no name that waits for the end of its
    /// line, with the place of the value.
    pub(super) waiting: Vec<(usize, Pos)>,
}

/// A statement that runs a value. A value the checker knows did its work
/// while the program was built.
fn ran(value: Expr) -> Step {
    match value.kind {
        ExprKind::Known(_) => nothing(),
        _ => Step::Run(value),
    }
}

/// The name of a function in the object file.
pub(super) fn symbol(tables: &Tables, signature: &Signature, source: &ast::Function) -> String {
    let name = &source.name;
    if matches!(source.body, Body::Foreign(_)) {
        return name.clone();
    }
    // No name of a program has a `.`, so no function can take this symbol.
    if signature.test {
        return format!("math_test.{name}");
    }
    // A library has its name in front of each of its symbols, so 2
    // libraries can have a function of the same name.
    let library = match tables.world.prefix(source.pos.origin.unit()) {
        Some(library) => format!("{library}."),
        None => String::new(),
    };
    // Each copy of a template is a function of its own, so the type of
    // its `T` is a part of its symbol. A `static` function has its type in
    // its symbol, so 2 types can have one of the same name.
    let of = match signature.copy {
        Some(copy) if copy.knowns != 0 => {
            format!("..{}.k{}", tables.symbol_name(copy.of), copy.knowns)
        }
        Some(copy) => format!("..{}", tables.symbol_name(copy.of)),
        None => String::new(),
    };
    if let Some(on_type) = &source.on_type {
        return format!("math_static_{library}{on_type}.{name}{of}");
    }
    let Some(owner) = signature.owner else {
        // The prefix keeps a function named like a C library one, `free` or `pow`,
        // from taking the place of that one at link time.
        return format!("math_fn_{library}{name}{of}");
    };
    let owner = tables.symbol_name(owner);
    // No name of a program has a `.`, so no function can take these symbols.
    match (BinaryOp::of_sign(name), signature.params.first()) {
        (Some(op), Some(right)) => {
            let right = tables.symbol_name(*right);
            format!("math_op_{library}{owner}.{}.{right}{of}", op.word())
        }
        (Some(_), None) => format!("math_op_{library}{owner}.neg{of}"),
        (None, _) => format!("math_fn_{library}{owner}.{name}{of}"),
    }
}

impl<'a> Scope<'a> {
    /// `valued` is the place of the constant whose value the code is, None
    /// for the body of a function. `unit` is the unit of the text the code
    /// stands in.
    pub(super) fn new(
        tables: &'a Tables<'a>,
        signature: &'a Signature<'a>,
        valued: Option<usize>,
        unit: Unit,
        reading: Reading,
    ) -> Self {
        // The value of a constant is no function, and a function written
        // in place there still needs a symbol no other code has.
        let symbol = valued.map_or_else(String::new, |index| {
            let source = tables.constants[index].source;
            match tables.world.prefix(source.pos.origin.unit()) {
                Some(library) => format!("math_const_{library}.{}", source.name),
                None => format!("math_const_{}", source.name),
            }
        });
        Self {
            floor: None,
            closures: Vec::new(),
            symbol,
            numbered: 0,
            reading,
            returns: None,
            lambda: None,
            found: Found::default(),
            depth: 0,
            blocks: Vec::new(),
            loop_blocks: Vec::new(),
            dropped: Vec::new(),
            took: Vec::new(),
            param_locals: Vec::new(),
            tries: Vec::new(),
            moved: Vec::new(),
            parted: Vec::new(),
            part_read: false,
            lending: false,
            walked: Vec::new(),
            lines: Vec::new(),
            waiting: Vec::new(),
            tables,
            signature,
            locals: Vec::new(),
            visible: Vec::new(),
            changes: None,
            changed_params: Vec::new(),
            waits: Vec::new(),
            wants: Vec::new(),
            unit,
            valued,
            expanding: valued.into_iter().collect(),
            hint: None,
            wrapped: None,
            expected: None,
            explicit: None,
            loops: 0,
        }
    }

    /// Reads the body of the function the scope is for. Gives how many
    /// locals its parameters are, the body, and what it gives.
    pub(super) fn body(
        &mut self,
        source: &'a ast::Function,
    ) -> Result<(usize, Option<typed::Block>, Type), Error> {
        let signature = self.signature;
        if let Some(owner) = signature.owner {
            // A `self` written in the head has the type of the block of
            // methods.
            if let Some(receiver) = &source.receiver {
                let written = self.written(&receiver.ty)?;
                if self.tables.settled(written) && !self.meet(written, owner) {
                    return Err(Error::at(
                        receiver.ty.pos,
                        format!(
                            "`self` of `{}` is {}, but it is written as {}",
                            source.name,
                            self.a(owner),
                            self.a(written)
                        ),
                    ));
                }
            }
            let kind = match owner {
                Type::Struct(_) => Kind::SelfValue,
                _ => Kind::NumberSelf,
            };
            let local = self.declare("self", owner, kind);
            self.param_locals.push((local, RECEIVER));
        }
        // A copy for values of reflection holds them as names the checker
        // knows, which no call passes.
        let knowns = match signature.copy {
            Some(copy) if copy.knowns != 0 => self.tables.known_values(copy.knowns),
            _ => Vec::new(),
        };
        let mut values = knowns.into_iter();
        let mut known_params = Vec::new();
        for (at, (param, ty)) in source.params.iter().zip(&signature.params).enumerate() {
            if signature.copy.is_some_and(|copy| copy.knowns != 0)
                && self.tables.meta_in(*ty).is_some()
            {
                known_params.push((param.name.as_str(), *ty, values.next()));
                continue;
            }
            let kind = if param.lent {
                Kind::Lent(None)
            } else if takes_heap(&param.ty) || signature.takes.contains(&at) {
                Kind::Taken
            } else {
                Kind::Parameter
            };
            let local = self.declare(&param.name, *ty, kind);
            self.param_locals.push((local, at));
        }
        let params = self.locals.len();
        for (name, ty, value) in known_params {
            match value {
                Some(value) => self.declare_known(name, value, ty),
                None => self.declare(name, ty, Kind::Parameter),
            };
        }
        let (body, gives) = match source.body.code() {
            Some(block) => {
                let mut body = self.block(block, signature.written)?;
                let gives = self.result(&mut body, block)?;
                self.close_own(gives);
                self.tries_fit(gives)?;
                (Some(body), gives)
            }
            None => (None, signature.result),
        };
        Ok((params, body, gives))
    }

    /// The value of a constant, of the type the source writes for it when
    /// it writes one.
    pub(super) fn constant(&mut self, source: &'a ast::Constant) -> Result<Expr, Error> {
        let wanted = match &source.ty {
            Some(ty) => Some(self.written(ty)?),
            None => None,
        };
        self.hint = wanted;
        let found = self.value(&source.value)?;
        let Some(wanted) = wanted else {
            return Ok(found);
        };
        let (found, fits) = self.coerce_at(found, wanted, source.value.pos);
        if fits {
            return Ok(found);
        }
        Err(self.declared_as(&source.name, wanted, found.ty, source.value.pos))
    }

    /// A new local, which a name can mean from here on.
    pub(super) fn declare(&mut self, name: &'a str, ty: Type, kind: Kind) -> usize {
        let index = self.locals.len();
        self.locals.push(Local {
            name,
            ty,
            kind,
            declared: None,
            known: None,
        });
        self.visible.push(index);
        index
    }

    /// A new name for a value the checker knows, of the type `ty`.
    pub(super) fn declare_known(&mut self, name: &'a str, value: Known, ty: Type) -> usize {
        let index = self.declare(name, ty, Kind::Known);
        self.locals[index].known = Some(value);
        index
    }

    /// The local a name means at this point.
    pub(super) fn find(&self, name: &str) -> Option<usize> {
        self.visible
            .iter()
            .copied()
            .find(|index| self.locals[*index].name == name)
    }

    /// A name can mean the constant at `index` of the list here. A
    /// function sees every constant. The value of a constant sees the ones
    /// in front of it in its own text, and every constant of another text.
    pub(super) fn sees(&self, index: usize) -> bool {
        let Some(valued) = self.valued else {
            return true;
        };
        let text = |at: usize| self.tables.constants[at].source.pos.origin;
        text(index) != text(valued) || index < valued
    }

    pub(super) fn statement(&mut self, statement: &'a Statement) -> Result<Step, Error> {
        match statement {
            Statement::Declare {
                name,
                pos,
                ty: None,
                value,
            } => {
                // `let` with no type: a new name whose value says its type.
                self.can_declare(name, *pos)?;
                if self.find(name).is_some() {
                    return Err(Error::at(
                        *pos,
                        format!("`{name}` is already defined in this function"),
                    ));
                }
                let wished = self.wished(*pos);
                self.hint = wished;
                let mut found = self.value(value)?;
                if let Some(wanted) = wished {
                    found = self.coerce(found, wanted).0;
                }
                let found = self.taken(found, value.pos)?;
                let ty = found.ty;
                self.note_name(*pos, ty);
                self.first_value(name, ty, found, Some(*pos), value.pos)
            }
            Statement::Declare {
                name,
                pos,
                ty: Some(ty),
                value,
            } => {
                self.can_declare(name, *pos)?;
                let wanted = self.written(ty)?;
                self.hint = Some(wanted);
                let found = self.value(value)?;
                let (found, fits) = self.coerce_at(found, wanted, value.pos);
                if !fits {
                    return Err(self.declared_as(name, wanted, found.ty, value.pos));
                }
                let found = self.taken(found, value.pos)?;
                if self.find(name).is_some() {
                    return Err(Error::at(
                        *pos,
                        format!("`{name}` is already defined in this function"),
                    ));
                }
                self.first_value(name, wanted, found, None, value.pos)
            }
            Statement::Assign { target, pos, value } => {
                if let Source::Variable(name) = &target.kind
                    && self.is_new(name, target.pos)?
                {
                    self.can_declare(name, target.pos)?;
                    // A later line that needs the name as another type
                    // says what type the value has.
                    let wished = self.wished(target.pos);
                    self.hint = wished;
                    let mut found = self.value(value)?;
                    if let Some(wanted) = wished {
                        found = self.coerce(found, wanted).0;
                    }
                    let found = self.taken(found, value.pos)?;
                    let ty = found.ty;
                    self.note_name(target.pos, ty);
                    return self.first_value(name, ty, found, Some(target.pos), value.pos);
                }
                self.changes_known(target)?;
                self.refilled(target);
                let (place, ty) = self.target(target, *pos)?;
                let value = self.typed(value, ty)?;
                let place = self.assigned(place, target.pos)?;
                Ok(Step::Set { place, value })
            }
            Statement::Guard {
                target,
                ty,
                pos,
                value,
                otherwise,
                fresh,
            } => self.guard(target, ty.as_ref(), *fresh, *pos, value, otherwise),
            Statement::Update { target, pos, value } => {
                // Only the refusal counts here: a constant cannot change.
                // A name that is not there yet is unknown, `+=` starts none.
                if let Source::Variable(name) = &target.kind {
                    self.is_new(name, target.pos)?;
                }
                self.changes_known(target)?;
                let (place, ty) = self.target(target, *pos)?;
                if self.now(ty) == Type::Text {
                    // The bytes of the piece are copied, so it stays.
                    let piece = self.lent(value, Type::Text, false)?;
                    return Ok(ran(Expr {
                        kind: ExprKind::Builtin {
                            op: Builtin::Text(TextOp::Append),
                            args: vec![piece],
                            changed: Some(place),
                        },
                        ty: Type::Unit,
                    }));
                }
                // The 1 of `x++` stands at the place of the `++` and is
                // never written, so it has no type to write.
                if value.pos == *pos {
                    self.note_converted(value.pos);
                }
                let sum = self.binary(BinaryOp::Add, target, value, *pos)?;
                if !self.meet(sum.ty, ty) {
                    return Err(Error::at(
                        *pos,
                        format!(
                            "{} is needed here, but `+` gives {}",
                            self.a(ty),
                            self.a(sum.ty)
                        ),
                    ));
                }
                Ok(Step::Set { place, value: sum })
            }
            Statement::Expr(expr) => {
                let value = self.expr(expr)?;
                self.unused(expr, &value);
                Ok(ran(value))
            }
            Statement::Drop { value: source, pos } => {
                let value = self.expr(source)?;
                self.unused(source, &value);
                if value.ty == Type::Unit {
                    return Err(Error::at(
                        *pos,
                        "this gives no value, so no `;` stands behind it",
                    ));
                }
                Ok(ran(value))
            }
            Statement::While { condition, body } => {
                let condition = self.condition(condition)?;
                let body = self.looped(body)?;
                Ok(Step::While { condition, body })
            }
            Statement::For {
                name,
                pos,
                ty,
                from,
                to,
                body,
            } => {
                // A counter with its type written takes both ends as that
                // type, like `for i: Z = 1..n`.
                let (start, end) = match ty {
                    Some(ty) => {
                        let wanted = self.written(ty)?;
                        (self.typed(from, wanted)?, self.typed(to, wanted)?)
                    }
                    None => (self.value(from)?, self.value(to)?),
                };
                for (side, value) in [(from, &start), (to, &end)] {
                    if !self.counts(value.ty) && self.tables.settled(value.ty) {
                        return Err(Error::at(
                            side.pos,
                            format!(
                                "the end of a range is a number, but this is {}",
                                self.a(value.ty)
                            ),
                        ));
                    }
                }
                // An end that is not known yet, like in the try of a
                // template, is no mistake.
                let settled =
                    self.now(start.ty) != Type::Unknown && self.now(end.ty) != Type::Unknown;
                if settled && !self.paired(start.ty, end.ty) {
                    return Err(Error::at(
                        to.pos,
                        format!(
                            "the 2 ends of a range are numbers of 1 type, but these are {} and {}",
                            self.a(start.ty),
                            self.a(end.ty)
                        ),
                    ));
                }
                // The counter is of the type that holds both ends.
                let (first, last) = (self.now(start.ty), self.now(end.ty));
                let counted = common(first, last).unwrap_or(first);
                let (from, to) = (self::to(start, counted), self::to(end, counted));
                self.can_declare(name, *pos)?;
                if self.find(name).is_some() {
                    return Err(Error::at(
                        *pos,
                        format!("`{name}` is already defined in this function"),
                    ));
                }
                // The counter is known only inside its loop.
                let outer = self.visible.len();
                if ty.is_none() {
                    self.note_name(*pos, counted);
                }
                let counter = self.declare(name, counted, Kind::Counter);
                let body = self.looped(body)?;
                self.visible.truncate(outer);
                Ok(Step::For {
                    counter,
                    from,
                    to,
                    body,
                })
            }
            Statement::Each {
                name,
                pos,
                ty,
                list,
                body,
            } => {
                let source = list;
                let list = self.value(list)?;
                let list_pos = source.pos;
                if let ExprKind::Known(Known::List(items)) = &list.kind {
                    return self.unrolled(name, (*pos, ty.is_some()), items.clone(), list.ty, body);
                }
                let element = match list.ty {
                    Type::Array(at) => self.tables.element(at),
                    Type::Unknown => Type::Unknown,
                    _ => {
                        return Err(Error::at(
                            list_pos,
                            format!(
                                "`for .. in` walks the elements of an array, but this is {}",
                                self.a(list.ty)
                            ),
                        ));
                    }
                };
                self.can_declare(name, *pos)?;
                if self.find(name).is_some() {
                    return Err(Error::at(
                        *pos,
                        format!("`{name}` is already defined in this function"),
                    ));
                }
                // The element is known only inside its loop.
                let outer = self.visible.len();
                let element = self.loop_element(element, list_pos)?;
                if let Some(ty) = ty {
                    let wanted = self.written(ty)?;
                    if !self.meet(element, wanted) {
                        return Err(Error::at(
                            ty.pos,
                            format!(
                                "`{name}` is {}, but it is written as {}",
                                self.a(element),
                                self.a(wanted)
                            ),
                        ));
                    }
                }
                if ty.is_none() {
                    self.note_name(*pos, element);
                }
                let element = self.declare(name, element, Kind::Element);
                let walks = self.walk(&list, source);
                let body = self.looped(body);
                if walks {
                    self.walked.pop();
                }
                let body = body?;
                self.visible.truncate(outer);
                Ok(Step::Each {
                    element,
                    list,
                    body,
                })
            }
            Statement::Return { value, pos } => self.returned(value.as_ref(), *pos),
            Statement::Break(pos) => self.left_loop("break", *pos).map(Step::Break),
            Statement::Continue(pos) => self.left_loop("continue", *pos).map(Step::Continue),
        }
    }

    /// A new local of type `ty` with its first value. `declared` is the
    /// place of its name when that value alone told its type. A value the
    /// checker knows gives a name the program holds nothing for.
    pub(super) fn first_value(
        &mut self,
        name: &'a str,
        ty: Type,
        value: typed::Expr,
        declared: Option<Pos>,
        pos: Pos,
    ) -> Result<Step, Error> {
        if let ExprKind::Known(known) = value.kind {
            self.declare_known(name, known, ty);
            return Ok(nothing());
        }
        if let Some(meta) = self.tables.meta_in(ty)
            && self.tables.settled(ty)
        {
            return Err(Error::at(
                pos,
                format!(
                    "a `{}` exists only while the program is built, so `{name}` needs a value known then",
                    meta.name()
                ),
            ));
        }
        let local = self.declare(name, ty, Kind::Variable);
        self.locals[local].declared = declared;
        let place = Place {
            local,
            reals: 0..self.size(ty),
            hops: Vec::new(),
            ty,
        };
        Ok(Step::Set { place, value })
    }

    /// What the body gives: the value it ends with. With a `->` in the
    /// source the body has to give that type.
    fn result(&mut self, body: &mut typed::Block, source: &Block) -> Result<Type, Error> {
        let found = body.ty();
        // A body that ends with a `return` gives what its `return`s give.
        let returns = matches!(source.statements.last(), Some(Statement::Return { .. }))
            && source.tail.is_none();
        let Some(wanted) = self.signature.written else {
            let Some(returned) = self.returns else {
                return Ok(found);
            };
            if returns || self.meet(found, returned) {
                return Ok(self.now(returned));
            }
            let pos = source.tail.as_ref().map_or(source.end, |tail| tail.pos);
            return Err(Error::at(
                pos,
                format!(
                    "`{}` ends with {}, but a `return` above gives {}",
                    self.signature.name,
                    self.a(found),
                    self.a(returned)
                ),
            ));
        };
        if returns || self.meet(wanted, found) {
            return Ok(wanted);
        }
        // A number that fits the written type with nothing lost becomes
        // one of that type.
        let from = self.now(found);
        if from.is_number() && wanted.is_number() && fits(from, wanted) {
            if let Some(tail) = body.tail.take() {
                body.tail = Some(Box::new(changed(*tail, wanted)));
            }
            return Ok(wanted);
        }
        let name = self.signature.name;
        let Some(tail) = &source.tail else {
            return Err(Error::at(
                source.end,
                format!(
                    "`{name}` must give a `{}`, but its body ends without a value",
                    self.type_name(wanted)
                ),
            ));
        };
        let problem = if found == Type::Unit {
            let what = match tail.kind {
                Source::If { .. } => "`if`",
                Source::Match { .. } => "match",
                _ => "call",
            };
            format!(
                "`{name}` must give a `{}`, but this {what} gives no value",
                self.type_name(wanted)
            )
        } else {
            format!(
                "`{name}` must give a `{}`, but this is {}",
                self.type_name(wanted),
                self.a(found)
            )
        };
        Err(Error::at(tail.pos, problem))
    }

    /// The error for a value that is not of the type its name is declared as.
    pub(super) fn declared_as(&self, name: &str, wanted: Type, found: Type, pos: Pos) -> Error {
        Error::at(
            pos,
            format!(
                "`{name}` is declared as {}, but this is {}",
                self.a(wanted),
                self.a(found)
            ),
        )
    }
}
