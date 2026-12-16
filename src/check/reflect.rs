//! Reflection: a type as a value the checker knows, and the values that
//! describe its parts. `T.type` is the `Type` of `T`, a match on a `Type`
//! gives its parts, like `T.type { Struct(info) .. }`, and the parts have
//! fields and methods, like `info.fields` and `field.get(value)`. The
//! checker runs all of it while it builds, so the program holds only the
//! code a person would write by hand.

mod enums;
mod lists;

use super::{
    body::Scope,
    builder::Made,
    call::wrong_count,
    expr::unknown,
    known::{constant, known},
    template::{Callee, Named, Owner, Pattern, Want},
};
use crate::{
    ast::{self, ANY, BOOL, OWN_ONLY, TEXT},
    error::{Error, Pos},
    meta::{Known, Meta},
    number::{self, Whole},
    typed::{Expr, ExprKind, Type, inherits},
};

/// The cases of `Type`, with how many values each holds.
const TYPE_CASES: [(&str, usize); 13] = [
    ("Bool", 0),
    ("Text", 0),
    ("Number", 1),
    ("Array", 1),
    ("Dict", 2),
    ("Option", 1),
    ("Result", 2),
    ("Struct", 1),
    ("Enum", 1),
    ("Function", 1),
    ("Handle", 1),
    ("Heap", 1),
    ("Weak", 1),
];

/// The cases of an optional value.
const OPTION_CASES: [(&str, usize); 2] = [("Some", 1), ("None", 0)];

/// The fields of each type of reflection, as a message lists them.
fn fields_of(meta: Meta) -> &'static str {
    match meta {
        Meta::Type => "no fields, a match on it gives its parts, like `T.type { Struct(info) .. }`",
        Meta::StructType => "the fields `name`, `fields` and `methods`",
        Meta::EnumType => "the fields `name` and `cases`",
        Meta::Case => "the fields `name`, `index` and `fields`",
        Meta::NumberType => "the fields `bits`, `signed` and `real`",
        Meta::FunctionType => "the fields `takes` and `gives`",
        Meta::Field => {
            "the fields `name`, `type`, `index`, `description`, `default`, `named` and `flag`"
        }
        Meta::Method => "the fields `name`, `params`, `result` and `changes`",
        Meta::Param => "the fields `name` and `type`",
    }
}

/// The methods of each type of reflection, as a message lists them.
fn methods_of(meta: Meta) -> &'static str {
    match meta {
        Meta::StructType => "the methods `field`, `method` and `builder`",
        Meta::EnumType => "the method `case`",
        Meta::Case => "the methods `is` and `builder`",
        Meta::Field => "the method `get`",
        Meta::Method => "the method `call`",
        Meta::Type | Meta::NumberType | Meta::FunctionType | Meta::Param => "no methods",
    }
}

fn whole(value: usize) -> Expr {
    known(Known::Whole(value as i128), Type::Whole(Whole::I64))
}

fn text(value: &str) -> Expr {
    known(Known::Text(value.to_string()), Type::Text)
}

fn truth(value: bool) -> Expr {
    known(Known::Bool(value), Type::Bool)
}

pub(super) fn type_value(ty: Type) -> Expr {
    known(Known::Type(ty), Type::Meta(Meta::Type))
}

/// A known value as a part of a list or an option, with its type.
fn held(expr: &Expr) -> Option<(Known, Type)> {
    Some((constant(expr)?, expr.ty))
}

impl<'a> Scope<'a> {
    /// The code is the try of a template with a `T` that is not known,
    /// which reads every branch.
    pub(super) fn trying(&self) -> bool {
        self.signature
            .copy
            .is_some_and(|copy| copy.of == Type::Unknown)
    }

    /// The `Type` a bare name means as a value: a type name in a copy of
    /// a template, or the name of a type. None for any other name.
    pub(super) fn type_name_value(&self, name: &str, pos: Pos) -> Result<Option<Expr>, Error> {
        if let Some(at) = self.generics().find(name) {
            let told = self.tables.told_of(self.signature.copy);
            return Ok(match told.get(at) {
                Some(Type::Unknown) => Some(unknown()),
                Some(Type::Unit) | None => None,
                Some(of) => Some(type_value(of)),
            });
        }
        if name == ANY {
            return Ok(None);
        }
        if let Some(ty) = number::named(name) {
            return Ok(Some(type_value(ty)));
        }
        if name == BOOL {
            return Ok(Some(type_value(Type::Bool)));
        }
        if name == TEXT {
            return Ok(Some(type_value(Type::Text)));
        }
        if let Some(meta) = Meta::named(name) {
            return Ok(Some(type_value(Type::Meta(meta))));
        }
        Ok(match self.tables.named_at(None, name, pos)? {
            Some(Named::Struct(index)) => Some(type_value(Type::Struct(index))),
            Some(Named::Handle(index)) => Some(type_value(Type::Handle(index))),
            Some(Named::Template(_)) | None => None,
        })
    }

    /// A known option of a value of the type `inner`.
    pub(super) fn known_option(
        &mut self,
        value: Option<(Known, Type)>,
        inner: Type,
        pos: Pos,
    ) -> Result<Expr, Error> {
        Ok(match self.option_of(inner, pos)? {
            Some(ty) => known(Known::Option(value.map(|(value, _)| Box::new(value))), ty),
            None => unknown(),
        })
    }

    /// A known array of values of the type `element`.
    pub(super) fn known_list(&self, items: Vec<Known>, element: Type) -> Expr {
        known(Known::List(items), self.tables.array_of(element))
    }

    /// The case of `Type` that a type is, with the values the case holds.
    /// None for a type with no case, like the one of a value that the
    /// program never holds.
    fn type_case(
        &mut self,
        ty: Type,
        pos: Pos,
    ) -> Result<Option<(&'static str, Vec<Expr>)>, Error> {
        let tables = self.tables;
        Ok(Some(match ty {
            Type::Bool => ("Bool", Vec::new()),
            Type::Text => ("Text", Vec::new()),
            Type::Real | Type::Float32 | Type::Whole(_) => (
                "Number",
                vec![known(Known::NumberType(ty), Type::Meta(Meta::NumberType))],
            ),
            Type::Array(at) => ("Array", vec![type_value(tables.element(at))]),
            Type::Dict(at) => {
                let (key, value) = tables.entry(at);
                ("Dict", vec![type_value(key), type_value(value)])
            }
            Type::Function(at) => (
                "Function",
                vec![known(
                    Known::FunctionType(at),
                    Type::Meta(Meta::FunctionType),
                )],
            ),
            Type::Handle(at) => ("Handle", vec![text(&tables.handles[at].name)]),
            Type::Heap(at) => ("Heap", vec![type_value(tables.heap_value(at))]),
            Type::Weak(at) => ("Weak", vec![type_value(tables.heap_value(at))]),
            Type::Struct(index) => match tables.copied[index] {
                Some((template, of)) if tables.is_option(template) => {
                    ("Option", vec![type_value(of)])
                }
                Some((template, _)) if tables.is_result(template) => {
                    let of = tables.structs[index].of[0];
                    let value =
                        (of != Type::Unit).then_some((Known::Type(of), Type::Meta(Meta::Type)));
                    let option = self.known_option(value, Type::Meta(Meta::Type), pos)?;
                    let error = tables.structs[index].cases[1].data[0];
                    ("Result", vec![option, type_value(error)])
                }
                _ if !tables.structs[index].cases.is_empty() => (
                    "Enum",
                    vec![known(Known::EnumType(index), Type::Meta(Meta::EnumType))],
                ),
                _ => (
                    "Struct",
                    vec![known(
                        Known::StructType(index),
                        Type::Meta(Meta::StructType),
                    )],
                ),
            },
            Type::Unit | Type::Unknown | Type::Open(_) | Type::Meta(_) | Type::Args(_) => {
                return Ok(None);
            }
        }))
    }

    /// A field of a value of reflection, like `field.name`.
    pub(super) fn meta_member(
        &mut self,
        base: Expr,
        meta: Meta,
        name: &str,
        pos: Pos,
    ) -> Result<Expr, Error> {
        // Only the try of a template reads a value of reflection that is
        // not known.
        let Some(value) = constant(&base) else {
            return Ok(unknown());
        };
        let tables = self.tables;
        Ok(match (value, name) {
            (Known::StructType(owner), "name") => text(&tables.labels[owner]),
            (Known::StructType(owner), "fields") => {
                let count = tables.structs[owner].fields.len();
                let fields = (0..count)
                    .map(|index| Known::Field {
                        owner,
                        case: None,
                        index,
                    })
                    .collect();
                self.known_list(fields, Type::Meta(Meta::Field))
            }
            (Known::StructType(owner), "methods") => match self.methods_of(owner, pos) {
                Some(methods) => {
                    let methods = methods.into_iter().map(Known::Method).collect();
                    self.known_list(methods, Type::Meta(Meta::Method))
                }
                None => unknown(),
            },
            (Known::StructType(owner), "builder") => {
                self.note_bare_call(pos);
                return self.builder_value(Made { owner, case: None }, pos);
            }
            (Known::Field { owner, case, index }, "name") => {
                text(&tables.slots(Made { owner, case })[index].0)
            }
            (Known::Field { owner, case, index }, "type") => {
                type_value(tables.slots(Made { owner, case })[index].1)
            }
            (Known::Field { index, .. }, "index") => whole(index),
            (Known::Field { owner, case, index }, "description" | "default" | "named" | "flag") => {
                let field = case
                    .is_none()
                    .then(|| tables.field_at(owner, index))
                    .flatten();
                match name {
                    "description" => text(field.map_or("", |(info, _)| &info.description)),
                    "default" => text(field.map_or("", |(info, _)| &info.spelling)),
                    "named" => truth(field.is_some_and(|(info, _)| info.named)),
                    _ => truth(field.is_some_and(|(info, _)| info.flag)),
                }
            }
            (Known::Method(function), "name") => text(tables.signatures[function].name),
            (Known::Method(function), "params") => {
                let count = tables.signatures[function].params.len();
                let params = (0..count)
                    .map(|index| Known::Param {
                        method: function,
                        index,
                    })
                    .collect();
                self.known_list(params, Type::Meta(Meta::Param))
            }
            (Known::Method(function), "result") => match tables.signatures[function].result {
                Type::Unknown => {
                    self.waits.push(function);
                    unknown()
                }
                Type::Unit => self.known_option(None, Type::Meta(Meta::Type), pos)?,
                gives => {
                    let value = Some((Known::Type(gives), Type::Meta(Meta::Type)));
                    self.known_option(value, Type::Meta(Meta::Type), pos)?
                }
            },
            (Known::Method(function), "changes") => {
                truth(tables.signatures[function].changes.is_some())
            }
            (Known::Param { method, index }, "name") => {
                text(&tables.sources[method].params[index].name)
            }
            (Known::Param { method, index }, "type") => {
                type_value(tables.signatures[method].params[index])
            }
            (Known::NumberType(ty), "bits") => whole(match ty {
                Type::Whole(kind) => usize::from(kind.bits),
                Type::Float32 => 32,
                _ => 64,
            }),
            (Known::NumberType(ty), "signed") => {
                truth(!matches!(ty, Type::Whole(kind) if !kind.signed))
            }
            (Known::NumberType(ty), "real") => truth(!matches!(ty, Type::Whole(_))),
            (Known::FunctionType(at), "takes") => {
                let (takes, _) = tables.callable(at);
                self.known_list(
                    takes.into_iter().map(Known::Type).collect(),
                    Type::Meta(Meta::Type),
                )
            }
            (value @ (Known::EnumType(_) | Known::Case { .. }), _) => {
                return self.enum_member(value, meta, name, pos);
            }
            (Known::FunctionType(at), "gives") => {
                let (_, gives) = tables.callable(at);
                let value =
                    (gives != Type::Unit).then_some((Known::Type(gives), Type::Meta(Meta::Type)));
                self.known_option(value, Type::Meta(Meta::Type), pos)?
            }
            _ => {
                return Err(Error::at(
                    pos,
                    format!("a `{}` has {}", meta.name(), fields_of(meta)),
                ));
            }
        })
    }

    /// The methods of a struct that are no templates, in the order of the
    /// source, then the ones it takes from each parent. None while a copy
    /// of a method of a template struct is not made yet, which asks for it.
    fn methods_of(&mut self, owner: usize, pos: Pos) -> Option<Vec<usize>> {
        let tables = self.tables;
        let mut found: Vec<usize> = match tables.copied[owner] {
            None => {
                let named = tables
                    .methods
                    .iter()
                    .filter(|((of, _), _)| *of == Owner::Struct(owner))
                    .map(|(_, at)| *at);
                let operators = tables
                    .operators
                    .iter()
                    .filter(|((ty, _), _)| *ty == Type::Struct(owner))
                    .map(|(_, at)| *at);
                named.chain(operators).collect()
            }
            Some((template, of)) => {
                let named = tables
                    .method_templates
                    .iter()
                    .filter(|((key, _), _)| *key == Owner::Template(template))
                    .map(|(_, at)| *at);
                let operators = tables.operator_templates.iter().copied().filter(|at| {
                    matches!(tables.templates[*at].owner, Some(Pattern::Of(made, _)) if made == template)
                });
                let asked = self.signature.copy.map_or(pos, |copy| copy.asked);
                let mut made = Vec::new();
                let mut waits = false;
                for method in named.chain(operators) {
                    match tables.copy_made(method, of) {
                        Some(at) => made.push(at),
                        None => {
                            self.wants.push(Want::Function {
                                template: method,
                                of,
                                knowns: 0,
                                asked,
                            });
                            waits = true;
                        }
                    }
                }
                if waits {
                    return None;
                }
                made
            }
        };
        found.sort_unstable();
        found.dedup();
        let mut parent = tables.structs[owner].parent;
        while let Some(at) = parent {
            let mut taken: Vec<usize> = tables
                .methods
                .iter()
                .filter(|((of, name), _)| *of == Owner::Struct(at) && !OWN_ONLY.contains(name))
                .map(|(_, at)| *at)
                .collect();
            taken.sort_unstable();
            found.append(&mut taken);
            parent = tables.structs[at].parent;
        }
        Some(found)
    }

    /// A method of a value of reflection, like `field.get(value)`.
    pub(super) fn meta_method(
        &mut self,
        base: Expr,
        meta: Meta,
        name: &str,
        args: &'a [ast::Expr],
        pos: Pos,
    ) -> Result<Expr, Error> {
        let Some(value) = constant(&base) else {
            for arg in args {
                if !super::captures::names(arg, true) {
                    self.expr(arg)?;
                }
            }
            return Ok(unknown());
        };
        let tables = self.tables;
        match (value, name, args) {
            (Known::StructType(owner), "builder", []) => {
                self.builder_value(Made { owner, case: None }, pos)
            }
            (Known::StructType(owner), "field", [arg]) => {
                let wanted = self.known_text(arg, name)?;
                let index = tables.structs[owner]
                    .fields
                    .iter()
                    .position(|field| field.name == wanted);
                let value = index.map(|index| {
                    let field = Known::Field {
                        owner,
                        case: None,
                        index,
                    };
                    (field, Type::Meta(Meta::Field))
                });
                self.known_option(value, Type::Meta(Meta::Field), pos)
            }
            (Known::StructType(owner), "method", [arg]) => {
                let wanted = self.known_text(arg, name)?;
                let Some(methods) = self.methods_of(owner, pos) else {
                    return Ok(unknown());
                };
                let found = methods
                    .into_iter()
                    .find(|at| tables.signatures[*at].name == wanted);
                let value = found.map(|at| (Known::Method(at), Type::Meta(Meta::Method)));
                self.known_option(value, Type::Meta(Meta::Method), pos)
            }
            (
                Known::Field {
                    owner,
                    case: Some(case),
                    index,
                },
                "get",
                [arg],
            ) => {
                let value = self.value(arg)?;
                self.case_part(value, (owner, case), index, arg.pos)
            }
            (
                Known::Field {
                    owner,
                    case: None,
                    index,
                },
                "get",
                [arg],
            ) => {
                let value = self.value(arg)?;
                match self.now(value.ty) {
                    Type::Struct(of) if of == owner => Ok(self.field_of(value, owner, index)),
                    Type::Unknown => Ok(unknown()),
                    other => Err(Error::at(
                        arg.pos,
                        format!(
                            "`{}` is a field of `{}`, but this is {}",
                            tables.structs[owner].fields[index].name,
                            tables.labels[owner],
                            self.a(other)
                        ),
                    )),
                }
            }
            (Known::Method(function), "call", [receiver, rest @ ..]) => {
                let receiver = self.value(receiver)?;
                let signature = &tables.signatures[function];
                let owner = signature.owner.unwrap_or(Type::Unknown);
                let ty = self.now(receiver.ty);
                let child = match (owner, ty) {
                    (Type::Struct(owner), Type::Struct(child)) => {
                        inherits(&tables.structs, child, owner)
                    }
                    _ => false,
                };
                if !tables.same(owner, ty) && !child {
                    return Err(Error::at(
                        args[0].pos,
                        format!(
                            "`{}` is a method of `{}`, but this is {}",
                            signature.name,
                            self.type_name(owner),
                            self.a(ty)
                        ),
                    ));
                }
                let callee = Callee::Function(function);
                if rest.is_empty() && signature.params.is_empty() && signature.result != Type::Unit
                {
                    self.read(callee, Some(receiver), pos)
                } else {
                    self.invoke(callee, Some(receiver), rest, pos)
                }
            }
            (Known::Method(_), "call", []) => Err(Error::at(
                pos,
                "`call` takes the value the method is called on first, like `method.call(value)`",
            )),
            (Known::StructType(_), "field" | "method", _) | (Known::Field { .. }, "get", _) => {
                Err(wrong_count(name, 1, args.len(), pos))
            }
            (value @ (Known::EnumType(_) | Known::Case { .. }), _, _) => {
                self.enum_method(value, meta, name, args, pos)
            }
            _ => Err(Error::at(
                pos,
                format!("a `{}` has {}", meta.name(), methods_of(meta)),
            )),
        }
    }

    /// A text the checker knows, which a method of reflection takes.
    fn known_text(&mut self, arg: &'a ast::Expr, method: &str) -> Result<String, Error> {
        let value = self.typed(arg, Type::Text)?;
        match constant(&value) {
            Some(Known::Text(text)) => Ok(text),
            _ => Err(Error::at(
                arg.pos,
                format!("`{method}` takes a text known while the program is built, like `\"id\"`"),
            )),
        }
    }

    /// A match on a value the checker knows: a `Type` or an option. Only
    /// the arm of its case is read. None for any other value.
    pub(super) fn known_match(
        &mut self,
        value: &Expr,
        arms: &'a [ast::Arm],
        open: Pos,
        hint: Option<Type>,
    ) -> Result<Option<Expr>, Error> {
        let Some(found) = constant(value) else {
            return Ok(None);
        };
        let tables = self.tables;
        let (cases, case, mut data): (&[(&str, usize)], &str, Vec<Expr>) = match (&found, value.ty)
        {
            (Known::Type(ty), _) => match self.type_case(*ty, open)? {
                Some((case, data)) => (&TYPE_CASES, case, data),
                None => {
                    return Err(Error::at(
                        open,
                        format!("{} is no case of `Type`, so it has no arms", self.a(*ty)),
                    ));
                }
            },
            (Known::Option(held), Type::Struct(owner)) => {
                let inner = tables.structs[owner]
                    .cases
                    .first()
                    .and_then(|case| case.data.first().copied())
                    .unwrap_or(Type::Unknown);
                match held {
                    Some(inner_value) => (
                        &OPTION_CASES,
                        "Some",
                        vec![known((**inner_value).clone(), inner)],
                    ),
                    None => (&OPTION_CASES, "None", Vec::new()),
                }
            }
            _ => return Ok(None),
        };
        let mut seen = vec![false; cases.len()];
        let mut rest = false;
        let mut chosen = None;
        for arm in arms {
            if rest {
                return Err(Error::at(
                    arm.pos,
                    "`_` stands for every case that is left, so no arm stands behind it",
                ));
            }
            let Some(name) = &arm.case else {
                rest = true;
                chosen = chosen.or(Some(arm));
                continue;
            };
            match (&arm.owner, &found) {
                (Some(written), Known::Type(_)) => type_owner(written)?,
                (Some(written), _) => self.arm_owner(written, value.ty)?,
                (None, Known::Type(_)) => self.note_prefix(arm.pos, Type::Meta(Meta::Type)),
                (None, _) => self.note_prefix(arm.pos, value.ty),
            }
            let Some(at) = cases.iter().position(|(known, _)| known == name) else {
                return Err(Error::at(
                    arm.pos,
                    format!("`{}` has no case `{name}`", self.type_name(value.ty)),
                ));
            };
            if seen[at] {
                return Err(Error::at(arm.pos, format!("`{name}` has an arm already")));
            }
            seen[at] = true;
            if name == case {
                chosen = Some(arm);
            }
        }
        if !rest && let Some(missing) = seen.iter().position(|seen| !seen) {
            return Err(Error::at(
                open,
                format!(
                    "this match has no arm for `{}`, add one, or `_` for every case that is left",
                    cases[missing].0
                ),
            ));
        }
        let Some(arm) = chosen else {
            return Ok(Some(unknown()));
        };
        let outer = self.visible.len();
        if arm.case.is_some() {
            if case == "Result" && arm.binds.len() == 1 {
                data.truncate(1);
            }
            super::cases::fits_binds(case, data.len(), &arm.binds, arm.pos)?;
            for (bind, value) in arm.binds.iter().zip(data) {
                let Some(name) = &bind.name else {
                    continue;
                };
                self.can_declare(name, bind.pos)?;
                if self.find(name).is_some() {
                    return Err(Error::at(
                        bind.pos,
                        format!("`{name}` is already defined in this function"),
                    ));
                }
                let found = held(&value);
                if bind.ty.is_none() {
                    self.note_name(bind.pos, found.as_ref().map_or(value.ty, |(_, ty)| *ty));
                }
                if let Some(written) = &bind.ty {
                    let ty = found.as_ref().map_or(value.ty, |(_, ty)| *ty);
                    let wanted = self.written(written)?;
                    if !self.meet(ty, wanted) {
                        return Err(Error::at(
                            written.pos,
                            format!(
                                "`{name}` is {}, but it is written as {}",
                                self.a(ty),
                                self.a(wanted)
                            ),
                        ));
                    }
                }
                match found {
                    Some((value, ty)) => {
                        self.declare_known(name, value, ty);
                    }
                    None => {
                        self.declare(name, value.ty, super::body::Kind::Variable);
                    }
                }
            }
        }
        let block = self.block(&arm.body, hint)?;
        self.visible.truncate(outer);
        let ty = block.ty();
        Ok(Some(Expr {
            kind: ExprKind::Block(block),
            ty,
        }))
    }

    /// A value that `print` or a text in braces writes. A `Type` is written
    /// by its name. Any other value of reflection has no text.
    pub(super) fn printable(&self, value: Expr, pos: Pos) -> Result<Expr, Error> {
        if let ExprKind::Known(Known::Type(ty)) = &value.kind {
            return Ok(text(&self.type_name(*ty)));
        }
        match self.tables.meta_in(value.ty) {
            Some(meta) => Err(Error::at(
                pos,
                format!(
                    "a `{}` exists only while the program is built, so it has no text. Write a part of it, like `field.name`",
                    meta.name()
                ),
            )),
            None => Ok(value),
        }
    }
}

/// The enum written in front of the case of an arm of a match on a type
/// is `Type`.
fn type_owner(written: &ast::TypeName) -> Result<(), Error> {
    if written.name == Meta::Type.name() && written.args.is_empty() && written.library.is_none() {
        return Ok(());
    }
    Err(Error::at(
        written.pos,
        format!(
            "a match on a type has the cases of `Type`, so its arms have no case of `{}`",
            written.name
        ),
    ))
}
