use super::{Signature, Tables};
use crate::{
    error::{Error, Pos, Unit},
    library::shared_method,
    typed::{Expr, ExprKind, Type, size},
};

impl Tables<'_> {
    // A field can name a struct before its fields and drop method are known.
    pub(super) fn check_atomic_types(&self) -> Result<(), Error> {
        for &(ty, pos) in &self.atomic_types {
            if !self.settled(ty) {
                continue;
            }
            if self.moves(ty) || matches!(ty, Type::Meta(_)) || size(&self.structs, ty) == 0 {
                return Err(Error::at(
                    pos,
                    format!(
                        "an atomic value needs a plain value that C can copy, got `{}`",
                        self.type_name(ty)
                    ),
                ));
            }
        }
        Ok(())
    }

    pub(super) fn check_shared_call(
        &self,
        symbol: &str,
        signature: &Signature,
        values: &mut [Expr],
        pos: Pos,
    ) -> Result<(), Error> {
        if !shared_method(symbol) {
            return Ok(());
        }
        let owner = signature.owner.unwrap_or(signature.result);
        let Type::Struct(index) = owner else {
            return Ok(());
        };
        let Some(&ty) = self.structs[index].of.first() else {
            return Err(Error::at(pos, "a shared value needs a type"));
        };
        if !self.settled(ty) {
            return Ok(());
        }
        if symbol.starts_with("Atomic_") {
            if symbol == "Atomic_add" && !ty.is_number() {
                return Err(Error::at(pos, "atomic addition needs a number"));
            }
            return Ok(());
        }
        self.transferable(ty, pos)?;
        if symbol == "Thread_spawn" {
            self.transferable(values[0].ty, pos)?;
            let ExprKind::Closure { captures, lent, .. } = &mut values[1].kind else {
                return Err(Error::at(
                    pos,
                    "use a named function or write the worker in the spawn call",
                ));
            };
            for (capture, borrowed) in captures.iter_mut().zip(lent) {
                self.transferable(capture.ty, pos)?;
                if *borrowed {
                    capture.kind = ExprKind::Cloned(Box::new(capture.clone()));
                    *borrowed = false;
                }
            }
        }
        Ok(())
    }

    pub(super) fn transferable(&self, ty: Type, pos: Pos) -> Result<(), Error> {
        if self.settled(ty)
            && (self.not_cloned(ty).is_some() || !self.can_send(ty, &mut Vec::new()))
        {
            return Err(Error::at(
                pos,
                format!("`{}` cannot be copied between threads", self.type_name(ty)),
            ));
        }
        Ok(())
    }

    fn can_send(&self, ty: Type, seen: &mut Vec<usize>) -> bool {
        match ty {
            Type::Unit | Type::Real | Type::Float32 | Type::Whole(_) | Type::Bool | Type::Text => {
                true
            }
            Type::Array(at) => self.can_send(self.element(at), seen),
            Type::Dict(at) => {
                let (key, value) = self.entry(at);
                self.can_send(key, seen) && self.can_send(value, seen)
            }
            Type::Struct(at) if seen.contains(&at) => true,
            Type::Struct(at) => {
                seen.push(at);
                let item = &self.structs[at];
                if matches!(item.name.as_str(), "Task" | "Future" | "MutexGuard") {
                    return false;
                }
                if item.unit == Unit::Std
                    && matches!(item.name.as_str(), "TcpListener" | "TcpStream")
                {
                    return true;
                }
                let fields = item.fields.iter().map(|field| field.ty);
                let cases = item.cases.iter().flat_map(|case| case.data.iter().copied());
                fields.chain(cases).all(|part| self.can_send(part, seen))
            }
            _ => false,
        }
    }
}
