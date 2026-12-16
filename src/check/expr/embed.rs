use std::str::from_utf8;

use super::{BYTE, Error, Expr, ExprKind, Pos, Scope, Source, Type, TypeName, ast};
use crate::error::Origin;

impl Scope<'_> {
    pub(super) fn embed(
        &self,
        name: &str,
        args: &[ast::Expr],
        types: &[Option<TypeName>],
        pos: Pos,
    ) -> Result<Expr, Error> {
        let [
            ast::Expr {
                kind: Source::Text(path),
                ..
            },
        ] = args
        else {
            return Err(Error::at(pos, format!("`{name}` needs one string literal")));
        };
        if !types.is_empty() {
            return Err(Error::at(pos, format!("`{name}` takes no type arguments")));
        }
        let world = self.tables.world;
        let index = match pos.origin {
            Origin::File(at) => at,
            Origin::Program => 0,
            _ => return Err(Error::at(pos, "embedding needs a source file")),
        };
        let (Some(inputs), Some(base), Some(file)) =
            (world.inputs, world.base, world.files.get(index))
        else {
            return Err(Error::at(pos, "embedding needs a source file"));
        };
        let bytes = inputs
            .load(&base.join(file), path)
            .map_err(|why| Error::at(pos, why))?;
        if name == "embed_text" {
            let text = from_utf8(&bytes)
                .map_err(|_| Error::at(pos, format!("invalid UTF-8 in {path}")))?;
            return Ok(Expr {
                kind: ExprKind::Text(text.to_owned()),
                ty: Type::Text,
            });
        }
        let values = bytes
            .iter()
            .map(|&byte| Expr {
                kind: ExprKind::Whole(u128::from(byte)),
                ty: BYTE,
            })
            .collect();
        Ok(Expr {
            kind: ExprKind::Array(values),
            ty: self.tables.array_of(BYTE),
        })
    }
}
