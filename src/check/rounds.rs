//! The rounds of the checker over the bodies: what each function gives,
//! which copies of the templates the code needs, and what has to hold
//! when every body is read.

mod header;
mod program;
mod update;

use std::mem::take;

use super::{
    dependencies::Dependencies,
    RECEIVER, Signature, Tables,
    body::{Scope, symbol},
    facts::Found,
    foreign::on_use,
    numbers::decide,
    template::{Named, Want},
};
use crate::{
    ast::{self, Body},
    error::{Error, Pos, Unit},
    meta::Known,
    typed::{Block, Expr, ExprKind, Function, Statement, Type},
};

/// The value a block gives when the checker knows it and the block does
/// nothing else.
pub(super) fn known_block(block: &Block) -> Option<Known> {
    let idle = block.steps.iter().all(|step| {
        matches!(step, Statement::Run(Expr { kind: ExprKind::Block(inner), .. })
            if inner.steps.is_empty() && inner.tail.is_none())
    });
    if !idle {
        return None;
    }
    match &block.tail.as_deref()?.kind {
        ExprKind::Known(value) => Some(value.clone()),
        ExprKind::Block(inner) => known_block(inner),
        _ => None,
    }
}

/// What a read of a body leaves when it stops at a mistake: the mistake,
/// and the copies of templates the body asked for in front of it. The
/// mistake can come from a copy that is not made yet, so those are still
/// made.
pub(super) struct Stopped {
    pub(super) error: Error,
    pub(super) wants: Vec<Want>,
}

/// What the checker read from 1 function.
pub(super) struct Read {
    pub(super) function: Function,
    /// What the body gives, `Type::Unknown` while a call it needs for that
    /// is not known yet.
    pub(super) gives: Type,
    /// Where the body first changes the struct of its method, if it does.
    pub(super) changes: Option<Pos>,
    /// The parameters the body takes, by their places in the head.
    pub(super) took: Vec<usize>,
    mutates: Vec<usize>,
    /// The functions the body calls whose result is not known yet.
    pub(super) waits: Vec<usize>,
    /// The copies of templates the body needs that are not made yet.
    pub(super) wants: Vec<Want>,
    /// The type of each number the body writes, with its place.
    pub(super) numbers: Vec<(Pos, Type)>,
    /// The functions made for the function values of the body.
    pub(super) closures: Vec<Function>,
    /// What the read finds on its own, for explicit code.
    pub(super) found: Found,
}

/// Reads the function at `index` of the list.
pub(super) fn function<'a>(tables: &'a Tables<'a>, index: usize) -> Result<Read, Stopped> {
    read(tables, &tables.signatures[index], tables.sources[index])
}

/// Reads the body of a function with the head `signature`.
pub(super) fn read<'a>(
    tables: &'a Tables<'a>,
    signature: &'a Signature<'a>,
    source: &'a ast::Function,
) -> Result<Read, Stopped> {
    let unit = source.pos.origin.unit();
    let name = symbol(tables, signature, source);
    // A later use can require ownership of a binding first read as a borrow.
    let mut owned = Vec::new();
    let (mut scope, params, body, gives) = loop {
        let reading = decide(|reading| {
            let mut first = Scope::new(tables, signature, None, unit, reading);
            first.loans.owned.clone_from(&owned);
            first.symbol.clone_from(&name);
            drop(first.body(source));
            first.reading
        });
        let mut scope = Scope::new(tables, signature, None, unit, reading);
        scope.symbol.clone_from(&name);
        scope.loans.owned.clone_from(&owned);
        let result = scope.body(source);
        if let Some(pos) = scope.loans.retry
            && !owned.contains(&pos)
        {
            owned.push(pos);
            continue;
        }
        match result {
            Ok((params, body, gives)) => break (scope, params, body, gives),
            Err(error) => {
                return Err(Stopped {
                    error,
                    wants: scope.wants,
                });
            }
        }
    };
    // With no code to read, the head says if the method changes its struct.
    let changes = match source.body {
        Body::Code(_) => scope.changes,
        Body::Foreign(_) | Body::Hidden { .. } | Body::ImportC => signature.changes,
    };
    let on_use = on_use(signature.copy.map_or(source.pos, |copy| copy.asked));
    if matches!(source.body, Body::Hidden { .. }) {
        let first = usize::from(signature.owner.is_some());
        scope
            .changed_params
            .extend(signature.mutates.iter().map(|at| first + at));
    }
    let world = tables.world;
    let header = header::Source {
        parameters: params,
        takes_self: signature.takes.contains(&RECEIVER),
        has_code: body.is_some() || signature.import_c.is_some(),
        on_use,
        building_std: world.own == Unit::Std,
        same_unit: unit == world.own,
        standard: unit == Unit::Std,
        ready_std: world.ready_std,
        specialized: signature.copy.is_some(),
    }.build(&scope);
    let function = Function {
        symbol: name,
        label: None,
        pos: source.pos,
        // A name the checker knows has no place in the program.
        locals: scope
            .locals
            .iter()
            .map(|local| match local.known {
                Some(_) => Type::Unit,
                None => local.ty,
            })
            .collect(),
        names: scope
            .locals
            .iter()
            .map(|local| local.name.to_string())
            .collect(),
        changed_params: header.changed,
        taking: header.taking,
        lent: header.lent,
        dropped: take(&mut scope.dropped),
        params,
        result: gives,
        method_of: match signature.owner {
            Some(Type::Struct(at)) => Some(at),
            _ => source.on_type.as_ref().and_then(|name| {
                match tables.struct_names.of(unit, name)? {
                    Named::Struct(at) => Some(at),
                    Named::Template(template) => {
                        if let Type::Struct(at) = gives
                            && tables.copied[at].is_some_and(|(owner, _)| owner == template)
                        {
                            return Some(at);
                        }
                        tables.struct_copies.find(template, signature.copy?.of, 0)
                    }
                    Named::Handle(_) => None,
                }
            }),
        },
        struct_method: matches!(
            signature.owner,
            Some(Type::Struct(at)) if tables.structs[at].cases.is_empty()
        ),
        changing: changes.is_some(),
        body,
        ready: header.ready,
        shared: header.shared,
        captures: None,
        foreign: tables.foreign_of(source),
        import_c: signature.import_c.clone(),
        asynchronous: source.asynchronous,
        on_use,
    };
    let mut found = take(&mut scope.found);
    found.note_gives(source.pos, gives);
    if function.changing {
        found.note_changing(source.pos);
    }
    // The `self` of a method is the first local, before the parameters.
    let first = usize::from(signature.owner.is_some());
    for (at, param) in source.params.iter().enumerate() {
        if function.changed_params.contains(&(first + at)) {
            found.note_changed(param.pos);
        }
        // A function value is only called, so it has no mark.
        let moves = signature
            .params
            .get(at)
            .is_some_and(|ty| tables.moves(*ty) && !matches!(ty, Type::Function(_)));
        if moves && !function.taking.contains(&(first + at)) && !function.mutates(first + at) {
            found.note_lent(param.pos);
        }
    }
    Ok(Read {
        function,
        gives,
        changes,
        took: take(&mut scope.took),
        mutates: header.mutates,
        numbers: scope.reading.known(),
        waits: scope.waits,
        wants: scope.wants,
        closures: scope.closures,
        found,
    })
}

/// Checks the value of the constant at `index` of the list. Gives the
/// copies of templates the value needs that are not made yet.
pub(super) fn constant<'a>(tables: &'a Tables<'a>, index: usize) -> Result<Vec<Want>, Stopped> {
    let constant = &tables.constants[index];
    let source = constant.source;
    let unit = source.pos.origin.unit();
    let signature = &constant.signature;
    let reading = decide(|reading| {
        let mut first = Scope::new(tables, signature, Some(index), unit, reading);
        // The second read tells a mistake that stops the first one.
        drop(first.constant(source));
        first.reading
    });
    let mut scope = Scope::new(tables, signature, Some(index), unit, reading);
    match scope.constant(source) {
        Ok(_) => Ok(scope.wants),
        Err(error) => Err(Stopped {
            error,
            wants: scope.wants,
        }),
    }
}

impl Tables<'_> {
    /// Reads the bodies until a whole round finds nothing new. A round
    /// finds what a function gives when no `->` says it, which methods
    /// change their struct, and which copies of the templates the code
    /// needs. A body can call a function below it, a method that calls a
    /// changing method on its own struct changes it too, and a copy has a
    /// body of its own that can need more copies. So 1 round is not
    /// enough. A function that calls itself gets what it gives from the
    /// block that does not.
    pub(super) fn infer(&mut self) -> Result<(), Error> {
        loop {
            let mut grew = false;
            let mut wants = Vec::new();
            // A value or a body with a mistake is refused by the pass
            // after this one.
            for index in 0..self.constants.len() {
                match constant(self, index) {
                    Ok(mut found)
                    | Err(Stopped {
                        wants: mut found, ..
                    }) => {
                        wants.append(&mut found);
                    }
                }
            }
            for index in 0..self.signatures.len() {
                let mut read = match function(self, index) {
                    Ok(read) => read,
                    Err(mut stopped) => {
                        wants.append(&mut stopped.wants);
                        continue;
                    }
                };
                let projection = super::projection::of(self, &read.function);
                let signature = &mut self.signatures[index];
                let known = read.function.body.as_ref().and_then(known_block);
                let update = update::Observation {
                    takes: &signature.takes,
                    took: &read.took,
                    mutates: &signature.mutates,
                    changed: &read.mutates,
                    asynchronous: read.function.asynchronous,
                    unknown: signature.result == Type::Unknown,
                    gives: read.gives != Type::Unknown,
                    changing: signature.changes.is_some(),
                    changes: read.changes.is_some(),
                    projection_differs: signature.projection != projection,
                    known_differs: signature.known != known,
                }.merge();
                if update.changed {
                    signature.projection = projection;
                    signature.known = known;
                    if update.result { signature.result = read.gives; }
                    if update.receiver { signature.changes = read.changes; }
                    signature.takes = update.takes;
                    signature.mutates = update.mutates;
                    grew = true;
                }
                wants.append(&mut read.wants);
            }
            for want in wants {
                grew |= self.grant(want)?;
            }
            grew |= self.grant_texts()?;
            if !grew {
                return Ok(());
            }
        }
    }

    /// Reads the body of each template once with a `T` that is not known.
    /// A mistake that no type of `T` could mend, like a name nothing has,
    /// shows this way with no use of the template.
    pub(super) fn try_templates(&mut self) -> Result<(), Error> {
        for template in 0..self.templates.len() {
            let source = self.templates[template].source;
            let signature = self.copy(template, Type::Unknown, 0, source.pos)?;
            read(self, &signature, source).map_err(|stopped| stopped.error)?;
        }
        Ok(())
    }

    /// A mistake in the copy of a template, told at the use that asked for
    /// the copy, with the line of the template it is in.
    pub(super) fn at_use(&self, index: usize, error: Error) -> Error {
        let signature = &self.signatures[index];
        let Some(copy) = signature.copy else {
            return error;
        };
        let place = match error.pos() {
            Some(pos) => format!("in line {} of", pos.line),
            None => "in".to_string(),
        };
        // A copy for values of reflection alone has no type name, and a
        // type of a template struct written with no `< >` has no name.
        let told = self.told_of(Some(copy));
        let named: Vec<String> = (0..told.count())
            .filter(|at| told.name(*at) != "_")
            .filter_map(|at| {
                let ty = told.get(at)?;
                Some(format!("`{}` as `{}`", told.name(at), self.type_name(ty)))
            })
            .collect();
        let with = if named.is_empty() {
            String::new()
        } else {
            format!(" with {}", named.join(" and "))
        };
        Error::at(
            copy.asked,
            format!("{}, {place} `{}`{with}", error.message(), signature.name),
        )
    }

    /// Every function has what it gives. One that has not needs its own
    /// result to tell it, like a function that calls itself in every block.
    /// `waits` are the calls of each function whose result is not known.
    pub(super) fn all_known(&self, waits: &[Vec<usize>]) -> Result<(), Error> {
        let mut graph = Dependencies::new();
        let mut unknown = Vec::with_capacity(waits.len());
        for (signature, calls) in self.signatures.iter().zip(waits) {
            unknown.push(i64::from(signature.result == Type::Unknown));
            for &target in calls {
                graph.add(target);
            }
            graph.finish();
        }
        let Some(at) = graph.unresolved(&unknown) else {
            return Ok(());
        };
        let name = self.signatures[at].name;
        Err(Error::at(
            self.sources[at].pos,
            format!(
                "cannot tell what `{name}` gives, every way through it needs what `{name}` gives. Write its type behind a `->`"
            ),
        ))
    }
}
