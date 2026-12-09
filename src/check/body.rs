//! The body of 1 function: its locals and the statements of its blocks.

use super::{
    Signature, Tables,
    template::{Pattern, Want, no_any},
};
use crate::{
    ast::{self, BinaryOp, Block, ExprKind as Source, Statement, TypeName},
    error::{Error, Pos},
    names::{is_small_case, small_case},
    typed::{self, Function, Place, Statement as Step, Type},
};

/// How a local came to be, which says if it may change.
#[derive(Clone, Copy)]
pub(super) enum Kind {
    /// A name the body gave its first value. It can get a new one.
    Variable,
    Parameter,
    /// The struct of a method.
    SelfValue,
}

pub(super) struct Local<'a> {
    pub(super) name: &'a str,
    pub(super) ty: Type,
    pub(super) kind: Kind,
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
    /// How many of the constants a name can mean. A function sees all of
    /// them, the value of a constant only the ones in front of it.
    seen: usize,
    /// The code is the value of a constant. It is put in at every use of
    /// the constant, so it has no locals of its own.
    constant: bool,
}

/// What the checker read from 1 function.
pub(super) struct Read {
    pub(super) function: Function,
    /// What the body gives, `Type::Unknown` while a call it needs for that
    /// is not known yet.
    pub(super) gives: Type,
    /// Where the body first changes the struct of its method, if it does.
    pub(super) changes: Option<Pos>,
    /// The functions the body calls whose result is not known yet.
    pub(super) waits: Vec<usize>,
    /// The copies of templates the body needs that are not made yet.
    pub(super) wants: Vec<Want>,
}

/// Reads the function at `index` of the list.
pub(super) fn function<'a>(tables: &'a Tables<'a>, index: usize) -> Result<Read, Error> {
    read(tables, &tables.signatures[index], tables.sources[index])
}

/// Reads the body of a function with the head `signature`.
pub(super) fn read<'a>(
    tables: &'a Tables<'a>,
    signature: &'a Signature<'a>,
    source: &'a ast::Function,
) -> Result<Read, Error> {
    let mut scope = Scope::new(tables, signature, None);
    if let Some(owner) = signature.owner {
        // A number is no place a method can change, so its `self` is like
        // a parameter.
        let kind = match owner {
            Type::Struct(_) => Kind::SelfValue,
            Type::Real | Type::Unit | Type::Unknown => Kind::Parameter,
        };
        scope.declare("self", owner, kind);
    }
    for (param, ty) in source.params.iter().zip(&signature.params) {
        scope.declare(&param.name, *ty, Kind::Parameter);
    }
    let params = scope.locals.len();
    let (body, gives) = match &source.body {
        Some(block) => {
            let body = scope.block(block)?;
            let gives = scope.result(&body, block)?;
            (Some(body), gives)
        }
        None => (None, signature.result),
    };
    let function = Function {
        symbol: symbol(tables, signature, source),
        locals: scope.locals.iter().map(|local| local.ty).collect(),
        params,
        result: gives,
        changing: scope.changes.is_some(),
        body,
    };
    Ok(Read {
        function,
        gives,
        changes: scope.changes,
        waits: scope.waits,
        wants: scope.wants,
    })
}

/// Checks the value of the constant at `index` of the list. Gives the
/// copies of templates the value needs that are not made yet.
pub(super) fn constant<'a>(tables: &'a Tables<'a>, index: usize) -> Result<Vec<Want>, Error> {
    let constant = &tables.constants[index];
    let source = constant.source;
    let mut scope = Scope::new(tables, &constant.signature, Some(index));
    let found = scope.value(&source.value)?;
    if let Some(ty) = &source.ty {
        let wanted = scope.written(ty)?;
        if !tables.same(wanted, found.ty) {
            return Err(scope.declared_as(&source.name, wanted, found.ty, source.value.pos));
        }
    }
    Ok(scope.wants)
}

/// The name of a function in the object file.
fn symbol(tables: &Tables, signature: &Signature, source: &ast::Function) -> String {
    let name = &source.name;
    if source.body.is_none() {
        return name.clone();
    }
    // Each copy of a template is a function of its own, so the type of
    // its `T` is a part of its symbol.
    let of = match signature.copy {
        Some(copy) => format!("..{}", tables.symbol_name(copy.of)),
        None => String::new(),
    };
    let Some(owner) = signature.owner else {
        // The prefix keeps a function named like a C library one, `exit` or `pow`,
        // from taking the place of that one at link time.
        return format!("math_fn_{name}{of}");
    };
    let owner = tables.symbol_name(owner);
    // No name of a program has a `.`, so no function can take these symbols.
    match (BinaryOp::of_sign(name), signature.params.first()) {
        (Some(op), Some(right)) => {
            let right = tables.symbol_name(*right);
            format!("math_op_{owner}.{}.{right}{of}", op.word())
        }
        (Some(_), None) => format!("math_op_{owner}.neg{of}"),
        (None, _) => format!("math_fn_{owner}.{name}{of}"),
    }
}

impl<'a> Scope<'a> {
    /// `constant` is the place of the constant whose value the code is,
    /// None for the body of a function.
    pub(super) fn new(
        tables: &'a Tables<'a>,
        signature: &'a Signature<'a>,
        constant: Option<usize>,
    ) -> Self {
        Self {
            tables,
            signature,
            locals: Vec::new(),
            visible: Vec::new(),
            changes: None,
            waits: Vec::new(),
            wants: Vec::new(),
            seen: constant.unwrap_or(tables.constants.len()),
            constant: constant.is_some(),
        }
    }

    /// A new local, which a name can mean from here on.
    fn declare(&mut self, name: &'a str, ty: Type, kind: Kind) -> usize {
        let index = self.locals.len();
        self.locals.push(Local { name, ty, kind });
        self.visible.push(index);
        index
    }

    /// The local a name means at this point.
    pub(super) fn find(&self, name: &str) -> Option<usize> {
        self.visible
            .iter()
            .copied()
            .find(|index| self.locals[*index].name == name)
    }

    /// A name can mean the constant at `index` of the list here.
    pub(super) fn sees(&self, index: usize) -> bool {
        index < self.seen
    }

    /// The statements of a `{ }` and the value it ends with. What the
    /// block declares is known only inside it.
    pub(super) fn block(&mut self, block: &'a Block) -> Result<typed::Block, Error> {
        let outer = self.visible.len();
        let mut steps = Vec::with_capacity(block.statements.len());
        for statement in &block.statements {
            steps.push(self.statement(statement)?);
        }
        let tail = match &block.tail {
            Some(tail) => Some(Box::new(self.expr(tail)?)),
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
                let found = self.value(value)?;
                let wanted = self.written(ty)?;
                if !self.tables.same(wanted, found.ty) {
                    return Err(self.declared_as(name, wanted, found.ty, value.pos));
                }
                if self.find(name).is_some() {
                    return Err(Error::at(
                        *pos,
                        format!("`{name}` is already defined in this function"),
                    ));
                }
                Ok(self.first_value(name, wanted, found))
            }
            Statement::Assign { target, pos, value } => {
                if let Source::Variable(name) = &target.kind
                    && self.is_new(name, target.pos)?
                {
                    self.can_declare(name, target.pos)?;
                    let found = self.value(value)?;
                    return Ok(self.first_value(name, found.ty, found));
                }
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
                let (place, ty) = self.target(target, *pos)?;
                let sum = self.binary(BinaryOp::Add, target, value, *pos)?;
                if !self.tables.same(sum.ty, ty) {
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
            Statement::Expr(expr) => Ok(Step::Run(self.expr(expr)?)),
            Statement::Drop { value, pos } => {
                let value = self.expr(value)?;
                if value.ty == Type::Unit {
                    return Err(Error::at(
                        *pos,
                        "this gives no value, so no `;` stands behind it",
                    ));
                }
                Ok(Step::Run(value))
            }
        }
    }

    /// The place a statement gives a new value, with the type of the value
    /// it holds now. `pos` is the place of the sign of the statement.
    fn target(&mut self, target: &'a ast::Expr, pos: Pos) -> Result<(Place, Type), Error> {
        let old = self.expr(target)?;
        let Some(place) = self.place(&old) else {
            return Err(Error::at(
                pos,
                "only a variable or a field of it can get a new value",
            ));
        };
        if let Some(name) = self.fixed(&place, target.pos) {
            return Err(Error::at(
                target.pos,
                format!("`{name}` is a parameter and cannot change"),
            ));
        }
        Ok((place, old.ty))
    }

    /// A bare name in front of a `=` is new by it: no local has the name,
    /// and in a method no field of its struct. A constant cannot get a
    /// new value.
    fn is_new(&self, name: &str, pos: Pos) -> Result<bool, Error> {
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
        if let Some(&index) = tables.constant_names.get(name)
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
    fn can_declare(&self, name: &str, pos: Pos) -> Result<(), Error> {
        if self.constant {
            return Err(Error::at(
                pos,
                "the value of a constant cannot declare a name",
            ));
        }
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

    /// A new local of type `ty` with its first value.
    fn first_value(&mut self, name: &'a str, ty: Type, value: typed::Expr) -> Step {
        let place = Place {
            local: self.declare(name, ty, Kind::Variable),
            reals: 0..self.size(ty),
        };
        Step::Set { place, value }
    }

    /// What the body gives: the value it ends with. With a `->` in the
    /// source the body has to give that type.
    fn result(&self, body: &typed::Block, source: &Block) -> Result<Type, Error> {
        let found = body.ty();
        let Some(wanted) = self.signature.written else {
            return Ok(found);
        };
        if self.tables.same(wanted, found) {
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
        Ok(self.filled(&pattern, of, ty.pos).unwrap_or(Type::Unknown))
    }

    /// The type a pattern is with `of` as its `T`. None while a struct of
    /// a template in it is not made yet.
    fn filled(&mut self, pattern: &Pattern, of: Option<Type>, pos: Pos) -> Option<Type> {
        match pattern {
            Pattern::Real => Some(Type::Real),
            Pattern::Struct(index) => Some(Type::Struct(*index)),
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
