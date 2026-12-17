use super::{
    Signature, Tables,
    body::{Kind, Scope},
    call::wrong_count,
    typing::{self, CallForm, CallRule},
    of_standard_library,
    template::{Generics, Named, Pattern},
};
use crate::{
    ast::{self, ANY, ARRAY, BOOL, Body, CTEXT, DICTIONARY, OPTION, TEXT, TypeName},
    error::{Error, Origin, Pos, Unit},
    library::FILES,
    meta::{BUILDER, Meta},
    number,
    typed::{CKind, Expr, ExprKind, Foreign, Handle, Place, Type, c_kind},
};

fn is_ctext(ty: &TypeName) -> bool {
    ty.library.is_none() && ty.name == CTEXT && ty.args.is_empty() && ty.list.is_none()
}

/// A `CText` or a `CText?`.
fn kept(ty: &TypeName) -> bool {
    is_ctext(ty)
        || (ty.library.is_none()
            && ty.name == OPTION
            && ty.list.is_none()
            && matches!(ty.args.as_slice(), [only] if is_ctext(only)))
}

/// The function belongs to a file of the standard library that a build
/// makes only when its code calls it.
pub(super) fn on_use(pos: Pos) -> bool {
    match pos.origin {
        Origin::Library(file) => FILES.get(file).is_some_and(|file| file.on_use),
        Origin::Program | Origin::File(_) | Origin::Export(_) => false,
    }
}

impl<'a> Tables<'a> {
    pub(super) fn foreign(&self, function: usize) -> bool {
        matches!(self.sources[function].body, Body::Foreign(_))
    }

    pub(super) fn read_handles(&mut self, program: &'a ast::Program) -> Result<(), Error> {
        for block in &program.imports {
            for handle in &block.handles {
                let name = handle.name.as_str();
                let unit = handle.pos.origin.unit();
                let built_in = [BOOL, TEXT, ANY, CTEXT, BUILDER, ARRAY, DICTIONARY].contains(&name)
                    || Meta::named(name).is_some();
                if built_in || number::named(name).is_some() {
                    return Err(Error::at(
                        handle.pos,
                        format!("`{name}` is built in and cannot be defined"),
                    ));
                }
                let struct_unit = program
                    .structs
                    .iter()
                    .map(|item| (item.name.as_str(), item.pos.origin.unit()))
                    .find(|(known, at)| *known == name && (*at == unit || *at == Unit::Std));
                match struct_unit {
                    Some((_, Unit::Std)) if unit != Unit::Std => {
                        return Err(Error::at(
                            handle.pos,
                            of_standard_library(&format!("`{name}`")),
                        ));
                    }
                    Some(_) => {
                        return Err(Error::at(
                            handle.pos,
                            format!("type `{name}` is defined twice"),
                        ));
                    }
                    None => {}
                }
                self.can_define(&self.struct_names, "type", name, handle.pos)?;
                self.struct_names
                    .insert(unit, name, Named::Handle(self.handles.len()));
                self.handles.push(Handle {
                    name: handle.name.clone(),
                    unit,
                    c_type: handle.c_type.clone(),
                    headers: block.headers.clone(),
                });
            }
        }
        Ok(())
    }

    /// A type of the head of a C function, where a `CText` is a `Text`.
    pub(super) fn foreign_pattern(
        &self,
        ty: &TypeName,
        generics: &mut Generics<'a>,
    ) -> Result<Pattern, Error> {
        if is_ctext(ty) {
            return Ok(Pattern::Text);
        }
        if kept(ty) {
            let Some(Named::Template(option)) = self.struct_names.of(Unit::Std, OPTION) else {
                return Err(Error::at(ty.pos, format!("unknown type `{OPTION}`")));
            };
            return Ok(Pattern::Of(option, vec![Pattern::Text]));
        }
        self.pattern(ty, generics)
    }

    pub(super) fn c_types_fit(
        &self,
        signature: &Signature,
        source: &ast::Function,
    ) -> Result<(), Error> {
        let Body::Foreign(foreign) = &source.body else {
            return Ok(());
        };
        let name = &source.name;
        for ((param, ty), out) in source
            .params
            .iter()
            .zip(&signature.params)
            .zip(&foreign.outs)
        {
            let Some(kind) = c_kind(&self.structs, *ty) else {
                return Err(self.no_c_type(*ty, param.ty.pos));
            };
            let pointer = matches!(kind, CKind::Text { .. } | CKind::Handle { .. });
            if *out && !pointer {
                return Err(Error::at(
                    param.pos,
                    format!(
                        "C gives only a text or a handle back through a parameter, and `{name}` gives a `{}` back here",
                        self.type_name(*ty)
                    ),
                ));
            }
            if !*out && kept(&param.ty) {
                return Err(Error::at(
                    param.ty.pos,
                    format!(
                        "a `{CTEXT}` is a text that C gives, so a value `{name}` takes is a `{TEXT}`"
                    ),
                ));
            }
        }
        if let Some(result) = &source.result
            && c_kind(&self.structs, signature.result).is_none()
        {
            return Err(self.no_c_type(signature.result, result.pos));
        }
        Ok(())
    }

    fn no_c_type(&self, ty: Type, pos: Pos) -> Error {
        Error::at(
            pos,
            format!(
                "C has no {}, a C function takes and gives numbers of up to 64 bits, `{BOOL}`, `{TEXT}`, `{CTEXT}` and handle types",
                self.type_name(ty)
            ),
        )
    }

    pub(super) fn foreign_of(&self, source: &ast::Function) -> Option<Foreign> {
        let Body::Foreign(foreign) = &source.body else {
            return None;
        };
        let block = self.imports.get(foreign.block)?;
        let mut flags: Vec<bool> = source.params.iter().map(|param| kept(&param.ty)).collect();
        flags.push(source.result.as_ref().is_some_and(kept));
        Some(Foreign {
            library: block.library.clone(),
            headers: block.headers.clone(),
            constant: foreign.constant,
            outs: foreign.outs.clone(),
            kept: flags,
            frees: block.frees.as_ref().map(|frees| frees.name.clone()),
        })
    }
}

impl<'a> Scope<'a> {
    pub(super) fn foreign_call(
        &mut self,
        function: usize,
        args: &'a [ast::Expr],
        pos: Pos,
    ) -> Result<Expr, Error> {
        let tables = self.tables;
        let source = tables.sources[function];
        let signature = &tables.signatures[function];
        let name = signature.name;
        let Body::Foreign(foreign) = &source.body else {
            return Err(Error::at(pos, format!("`{name}` is no C function")));
        };
        if typing::call(CallForm::Explicit, signature.params.len(), args.len(), false) == CallRule::WrongCount {
            return Err(wrong_count(name, signature.params.len(), args.len(), pos));
        }
        let mut values = Vec::new();
        let mut outs = Vec::new();
        for ((arg, wanted), out) in args.iter().zip(&signature.params).zip(&foreign.outs) {
            if *out {
                outs.push(self.out_place(arg, *wanted, name)?);
            } else {
                // C reads a text it is given and keeps no part of it.
                values.push(self.lent(arg, *wanted, false)?);
            }
        }
        Ok(Expr {
            kind: ExprKind::Foreign {
                function,
                args: values,
                outs,
            },
            ty: signature.result,
        })
    }

    /// A new name, or a variable of the type.
    fn out_place(&mut self, arg: &'a ast::Expr, ty: Type, name: &str) -> Result<Place, Error> {
        // A new name written with `let`, like `let found: SQLite3?`.
        if let ast::ExprKind::Fresh {
            name: local,
            ty: written,
        } = &arg.kind
        {
            self.can_declare(local, arg.pos)?;
            if self.find(local).is_some() {
                return Err(Error::at(
                    arg.pos,
                    format!("`{local}` is already defined in this function"),
                ));
            }
            if let Some(written) = written {
                let wanted = self.written(written)?;
                if !self.meet(wanted, ty) {
                    return Err(Error::at(
                        written.pos,
                        format!(
                            "`{name}` gives {} back here, but `{local}` is written as {}",
                            self.a(ty),
                            self.a(wanted)
                        ),
                    ));
                }
            }
            if written.is_none() {
                self.note_name(arg.pos, ty);
            }
            let index = self.declare(local, ty, Kind::Variable);
            return Ok(Place {
                local: index,
                reals: 0..self.size(ty),
                hops: Vec::new(),
                ty,
            });
        }
        match &arg.kind {
            ast::ExprKind::Variable(local) if self.is_new(local, arg.pos)? => {
                self.can_declare(local, arg.pos)?;
                self.note_name(arg.pos, ty);
                let index = self.declare(local, ty, Kind::Variable);
                return Ok(Place {
                    local: index,
                    reals: 0..self.size(ty),
                    hops: Vec::new(),
                    ty,
                });
            }
            ast::ExprKind::Variable(_) | ast::ExprKind::Field { .. } => {}
            _ => {
                return Err(Error::at(
                    arg.pos,
                    format!("`{name}` gives a value back here, so a name stands here"),
                ));
            }
        }
        let (place, old) = self.target(arg, arg.pos)?;
        if !self.meet(old, ty) {
            return Err(Error::at(
                arg.pos,
                format!(
                    "`{name}` gives {} back here, but this is {}",
                    self.a(ty),
                    self.a(old)
                ),
            ));
        }
        Ok(place)
    }
}
