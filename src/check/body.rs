//! The body of 1 function: its locals and the statements of its blocks.

use super::{
    Signature, Tables,
    functions::free_name,
    known::nothing,
    names::Seen,
    numbers::{Reading, changed, to},
    template::{Pattern, Want, no_any},
};
use crate::{
    ast::{self, BinaryOp, Block, Body, ExprKind as Source, Statement, TypeName},
    error::{Error, Pos, Unit},
    meta::Known,
    names::{is_small_case, small_case},
    number::{common, fits},
    typed::{self, Builtin, Expr, ExprKind, Function, Place, Statement as Step, TextOp, Type},
};

/// How a local came to be, which says if it may change.
#[derive(Clone, Copy)]
pub(super) enum Kind {
    /// A name the body gave its first value. It can get a new one.
    Variable,
    Parameter,
    /// The struct of a method.
    SelfValue,
    /// The counter of a `for`, which only the loop steps.
    Counter,
    /// The element of a `for .. in`, which only the loop sets.
    Element,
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
    /// has `T` only in what it gives takes its `T` from.
    pub(super) expected: Option<Expected>,
    /// The `T` the call that is read writes in `< >`.
    pub(super) explicit: Option<Type>,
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
    /// Each `?` of the body, with its place and whether it stands behind
    /// an optional value.
    pub(super) tries: Vec<(Pos, bool)>,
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
    // its `T` is a part of its symbol.
    let of = match signature.copy {
        Some(copy) if copy.knowns != 0 => {
            format!("..{}.k{}", tables.symbol_name(copy.of), copy.knowns)
        }
        Some(copy) => format!("..{}", tables.symbol_name(copy.of)),
        None => String::new(),
    };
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
            tries: Vec::new(),
            tables,
            signature,
            locals: Vec::new(),
            visible: Vec::new(),
            changes: None,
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
            // A number is no place a method can change, so its `self` is
            // like a parameter.
            let kind = match owner {
                Type::Struct(_) => Kind::SelfValue,
                _ => Kind::Parameter,
            };
            self.declare("self", owner, kind);
        }
        // A copy for values of reflection holds them as names the checker
        // knows, which no call passes.
        let knowns = match signature.copy {
            Some(copy) if copy.knowns != 0 => self.tables.known_values(copy.knowns),
            _ => Vec::new(),
        };
        let mut values = knowns.into_iter();
        let mut known_params = Vec::new();
        for (param, ty) in source.params.iter().zip(&signature.params) {
            if signature.copy.is_some_and(|copy| copy.knowns != 0)
                && self.tables.meta_in(*ty).is_some()
            {
                known_params.push((param.name.as_str(), *ty, values.next()));
                continue;
            }
            self.declare(&param.name, *ty, Kind::Parameter);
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
        let (found, fits) = self.coerce(found, wanted);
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

    /// The statements of a `{ }` and the value it ends with. What the
    /// block declares is known only inside it. `hint` is the type the place
    /// of its value has, when it is known.
    pub(super) fn block(
        &mut self,
        block: &'a Block,
        hint: Option<Type>,
    ) -> Result<typed::Block, Error> {
        let outer = self.visible.len();
        let mut steps = Vec::with_capacity(block.statements.len());
        for statement in &block.statements {
            steps.push(self.statement(statement)?);
        }
        let tail = match &block.tail {
            Some(tail) => {
                self.hint = hint;
                Some(Box::new(self.expr(tail)?))
            }
            None => None,
        };
        self.visible.truncate(outer);
        Ok(typed::Block { steps, tail })
    }

    fn statement(&mut self, statement: &'a Statement) -> Result<Step, Error> {
        match statement {
            Statement::Declare {
                name,
                pos,
                ty,
                value,
            } => {
                self.can_declare(name, *pos)?;
                let wanted = self.written(ty)?;
                self.hint = Some(wanted);
                let found = self.value(value)?;
                let (found, fits) = self.coerce(found, wanted);
                if !fits {
                    return Err(self.declared_as(name, wanted, found.ty, value.pos));
                }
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
                    let ty = found.ty;
                    return self.first_value(name, ty, found, Some(target.pos), value.pos);
                }
                self.changes_known(target)?;
                let (place, ty) = self.target(target, *pos)?;
                let value = self.typed(value, ty)?;
                Ok(Step::Set { place, value })
            }
            Statement::Update { target, pos, value } => {
                // Only the refusal counts here: a constant cannot change.
                // A name that is not there yet is unknown, `+=` starts none.
                if let Source::Variable(name) = &target.kind {
                    self.is_new(name, target.pos)?;
                }
                self.changes_known(target)?;
                let (place, ty) = self.target(target, *pos)?;
                if self.now(ty) == Type::Text {
                    let piece = self.typed(value, Type::Text)?;
                    return Ok(ran(Expr {
                        kind: ExprKind::Builtin {
                            op: Builtin::Text(TextOp::Append),
                            args: vec![piece],
                            changed: Some(place),
                        },
                        ty: Type::Unit,
                    }));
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
            Statement::Expr(expr) => Ok(ran(self.expr(expr)?)),
            Statement::Drop { value, pos } => {
                let value = self.expr(value)?;
                if value.ty == Type::Unit {
                    return Err(Error::at(
                        *pos,
                        "this gives no value, so no `;` stands behind it",
                    ));
                }
                Ok(ran(value))
            }
            Statement::While { condition, body } => {
                let condition = self.typed(condition, Type::Bool)?;
                let body = self.looped(body)?;
                Ok(Step::While { condition, body })
            }
            Statement::For {
                name,
                pos,
                from,
                to,
                body,
            } => {
                let (start, end) = (self.value(from)?, self.value(to)?);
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
                list,
                body,
            } => {
                let list_pos = list.pos;
                let list = self.value(list)?;
                if let ExprKind::Known(Known::List(items)) = &list.kind {
                    return self.unrolled(name, *pos, items.clone(), list.ty, body);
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
                let element = self.declare(name, element, Kind::Element);
                let body = self.looped(body)?;
                self.visible.truncate(outer);
                Ok(Step::Each {
                    element,
                    list,
                    body,
                })
            }
            Statement::Return { value, pos } => self.returned(value.as_ref(), *pos),
            Statement::Break(pos) => self.in_loop("break", *pos).map(|()| Step::Break),
            Statement::Continue(pos) => self.in_loop("continue", *pos).map(|()| Step::Continue),
        }
    }

    /// The body of a loop. A loop gives no value, so its body gives none.
    pub(super) fn looped(&mut self, body: &'a Block) -> Result<typed::Block, Error> {
        self.loops += 1;
        let block = self.block(body, None)?;
        self.loops -= 1;
        if let Some(tail) = &body.tail
            && !matches!(block.ty(), Type::Unit | Type::Unknown)
        {
            return Err(Error::at(
                tail.pos,
                "a loop gives no value, end this line with `;`",
            ));
        }
        Ok(block)
    }

    /// Refuses `break` or `continue`, the word, with no loop around it.
    fn in_loop(&self, word: &str, pos: Pos) -> Result<(), Error> {
        if self.loops == 0 {
            return Err(Error::at(
                pos,
                format!("`{word}` stands only inside a loop"),
            ));
        }
        Ok(())
    }

    /// The place a statement gives a new value, with the type of the value
    /// it holds now. `pos` is the place of the sign of the statement.
    pub(super) fn target(
        &mut self,
        target: &'a ast::Expr,
        pos: Pos,
    ) -> Result<(Place, Type), Error> {
        let old = self.expr(target)?;
        let Some(place) = self.place(&old) else {
            return Err(Error::at(
                pos,
                "only a variable or a field of it can get a new value",
            ));
        };
        if let Some(what) = self.fixed(&place, target.pos) {
            return Err(Error::at(target.pos, format!("{what} and cannot change")));
        }
        Ok((place, old.ty))
    }

    /// A bare name in front of a `=` is new by it: no local has the name,
    /// and in a method no field of its struct. A constant cannot get a
    /// new value.
    pub(super) fn is_new(&self, name: &str, pos: Pos) -> Result<bool, Error> {
        if self.find(name).is_some() {
            return Ok(false);
        }
        let tables = self.tables;
        if let Some(Type::Struct(owner)) = self.signature.owner
            && tables.structs[owner]
                .fields
                .iter()
                .any(|field| field.name == name)
        {
            return Ok(false);
        }
        if let Seen::One(index) = tables.constant_names.seen(tables.world, self.unit, name)
            && self.sees(index)
        {
            return Err(Error::at(
                pos,
                format!("`{name}` is a constant and cannot change"),
            ));
        }
        Ok(true)
    }

    /// Refuses a name that cannot be declared here.
    pub(super) fn can_declare(&self, name: &str, pos: Pos) -> Result<(), Error> {
        if self.valued.is_some() {
            return Err(Error::at(
                pos,
                "the value of a constant cannot declare a name",
            ));
        }
        free_name(name, pos)?;
        if !is_small_case(name) {
            return Err(Error::at(
                pos,
                format!(
                    "`{name}` is declared in a function, so it is written in small letters, like `{}`",
                    small_case(name)
                ),
            ));
        }
        Ok(())
    }

    /// A new local of type `ty` with its first value. `declared` is the
    /// place of its name when that value alone told its type. A value the
    /// checker knows gives a name the program holds nothing for.
    fn first_value(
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

    /// The type the source names at `ty`. It is not known while a struct of
    /// a template in it is not made yet: this asks for the struct then.
    pub(super) fn written(&mut self, ty: &TypeName) -> Result<Type, Error> {
        let pattern = self.tables.pattern(ty)?;
        let of = self.signature.copy.map(|copy| copy.of);
        if of.is_none() && pattern.any() {
            return Err(no_any(ty, "this code is in none"));
        }
        let found = self.filled(&pattern, of, ty.pos).unwrap_or(Type::Unknown);
        self.tables.keys_fit(found, ty.pos)?;
        Ok(found)
    }

    /// The type a pattern is with `of` as its `T`. None while a struct of
    /// a template in it is not made yet.
    pub(super) fn filled(&mut self, pattern: &Pattern, of: Option<Type>, pos: Pos) -> Option<Type> {
        match pattern {
            Pattern::Number(number) => Some(*number),
            Pattern::Bool => Some(Type::Bool),
            Pattern::Text => Some(Type::Text),
            Pattern::Unit => Some(Type::Unit),
            Pattern::Struct(index) => Some(Type::Struct(*index)),
            Pattern::Handle(index) => Some(Type::Handle(*index)),
            Pattern::Meta(meta) => Some(Type::Meta(*meta)),
            Pattern::Any => of,
            Pattern::Of(template, inner) => {
                let of = self.filled(inner, of, pos)?;
                let template = *template;
                let made = self.tables.struct_copies.get(&(template, of)).copied();
                if made.is_none() {
                    self.wants.push(Want::Struct { template, of, pos });
                }
                made.map(Type::Struct)
            }
            // A part that waits for a copy is not known yet. The type
            // stands without it, so a function written for it is read.
            Pattern::Function(takes, gives) => {
                let mut part = |ty: &Pattern| self.filled(ty, of, pos).unwrap_or(Type::Unknown);
                let taken = takes.iter().map(&mut part).collect();
                let gives = part(gives);
                Some(self.tables.function_of(taken, gives))
            }
            Pattern::Array(inner) => {
                let inner = self.filled(inner, of, pos)?;
                Some(self.tables.array_of(inner))
            }
            Pattern::Dict(key, value) => {
                let key = self.filled(key, of, pos)?;
                let value = self.filled(value, of, pos)?;
                Some(self.tables.dict_of(key, value))
            }
        }
    }

    /// The error for a value that is not of the type its name is declared as.
    fn declared_as(&self, name: &str, wanted: Type, found: Type, pos: Pos) -> Error {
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
