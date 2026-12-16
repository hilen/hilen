use super::{
    RECEIVER,
    body::Scope,
    expr::unknown,
    template::{Callee, Named, Owner, Want},
};
use crate::{
    ast::{self, NEW},
    error::{Error, Pos, Unit},
    typed::{Block, Expr, ExprKind, Function, Type},
};

impl<'a> Scope<'a> {
    // An immediate wait can run the call without allocating a future.
    pub(super) fn wait_operand(
        &mut self,
        base: &'a ast::Expr,
        name: &str,
        pos: Pos,
    ) -> Result<(Expr, bool), Error> {
        let operation = match name {
            "await" => "Future_await",
            "join" => "Future_join",
            _ => return self.expr(base).map(|value| (value, false)),
        };
        let outer = self.immediate.replace(base.pos);
        let value = self.expr(base);
        let direct = self.immediate.is_none();
        self.immediate = outer;
        let value = value?;
        if direct {
            self.check_task_call(operation, pos)?;
        }
        Ok((value, direct))
    }

    pub(super) fn schedule(
        &mut self,
        call: &'a ast::Expr,
        detached: bool,
        pos: Pos,
    ) -> Result<Expr, Error> {
        let outer = self.launch.replace((call.pos, detached));
        let result = self.expr(call);
        let scheduled = self.launch.is_none();
        self.launch = outer;
        let result = result?;
        if self.tables.settled(result.ty) {
            let expected = if detached { "DetachedTask" } else { "Task" };
            if !scheduled
                || !matches!(result.ty, Type::Struct(at) if self.tables.structs[at].name == expected)
            {
                return Err(Error::at(
                    pos,
                    "write a function call after `spawn` or `detach`",
                ));
            }
        }
        Ok(result)
    }

    pub(super) fn scoped(&self, ty: Type) -> bool {
        matches!(ty, Type::Struct(at) if self.tables.structs[at].name == "Task")
    }

    pub(super) fn binding_value(&mut self, found: Expr, pos: Pos) -> Result<Expr, Error> {
        self.bind_slice(&found, pos)?;
        if self.scoped(found.ty)
            && let ExprKind::Call { function, .. } = &found.kind
            && self.tables.signatures[*function].import_c.as_deref() == Some("Task_new")
        {
            return Ok(found);
        }
        if self.loan_source(&found, pos).is_some() {
            return Ok(found);
        }
        self.taken(found, pos)
    }

    pub(super) fn check_unused_task(&self, ty: Type, pos: Pos) -> Result<(), Error> {
        if let Type::Struct(at) = ty {
            match self.tables.structs[at].name.as_str() {
                "Future" => return Err(Error::at(pos, "unused future, use `.await` or `.join`")),
                "MutexLock" => {
                    return Err(Error::at(
                        pos,
                        "use `.await` or `.join` to acquire the lock",
                    ));
                }
                "Task" => {
                    return Err(Error::at(
                        pos,
                        "keep the task to wait for it or use `detach`",
                    ));
                }
                _ => {}
            }
        }
        Ok(())
    }

    pub(super) fn check_task_call(&self, symbol: &str, pos: Pos) -> Result<(), Error> {
        let asynchronous = self.asynchronous && self.floor.is_none();
        let problem = match symbol {
            "Future_new" | "Task_new" | "DetachedTask_new" => {
                "use an async call, `spawn` or `detach`"
            }
            "Future_await" | "Task_await" | "DetachedTask_await" | "MutexLock_await"
                if !asynchronous =>
            {
                "`.await` needs an async function"
            }
            "Mutex_load" | "Mutex_update" if asynchronous => {
                "use `.lock.await` and access the value through the guard"
            }
            "Future_join" | "MutexLock_join" | "Task_join" | "DetachedTask_join"
            | "Thread_join"
                if asynchronous =>
            {
                "a blocking `.join` needs an ordinary function"
            }
            _ => return Ok(()),
        };
        Err(Error::at(pos, problem))
    }

    pub(super) fn deferred(
        &mut self,
        function: usize,
        captures: Vec<Expr>,
        result: Type,
        detached: Option<bool>,
        pos: Pos,
    ) -> Result<Expr, Error> {
        let tables = self.tables;
        if detached.is_some() {
            self.launch = None;
        }
        if !tables.settled(result) || captures.iter().any(|arg| !tables.settled(arg.ty)) {
            return Ok(unknown());
        }
        let class = match detached {
            None => "Future",
            Some(false) => "Task",
            Some(true) => "DetachedTask",
        };
        for arg in &captures {
            tables.transferable(arg.ty, pos)?;
        }
        tables.transferable(result, pos)?;
        let Some(Named::Template(at)) = tables.struct_names.of(Unit::Std, class) else {
            return Err(Error::at(pos, format!("missing standard type `{class}`")));
        };
        let Some(&Callee::Template(template)) = tables.statics.get(&(Owner::Template(at), NEW))
        else {
            return Err(Error::at(pos, format!("missing constructor for `{class}`")));
        };
        let Some(&make) = tables.function_copies.get(&(template, result, 0)) else {
            self.wants.push(Want::Function {
                template,
                of: result,
                knowns: 0,
                asked: self.signature.copy.map_or(pos, |copy| copy.asked),
            });
            return Ok(unknown());
        };
        let signature = &tables.signatures[function];
        let symbol = format!("{}.fn{}", self.symbol, self.numbered);
        self.numbered += 1;
        let ty = tables.function_of(Vec::new(), result);
        let mut locals = vec![ty];
        let mut names = vec!["itself".to_string()];
        let mut args = Vec::new();
        for arg in &captures {
            let local = locals.len();
            locals.push(arg.ty);
            names.push(format!("arg{local}"));
            let param = match (signature.owner, local) {
                (Some(_), 1) => RECEIVER,
                (Some(_), _) => local - 2,
                _ => local - 1,
            };
            let value = Expr {
                kind: ExprKind::Local(local),
                ty: arg.ty,
            };
            args.push(if signature.takes.contains(&param) {
                Expr {
                    kind: ExprKind::Cloned(Box::new(value)),
                    ty: arg.ty,
                }
            } else {
                value
            });
        }
        let count = captures.len();
        let work = Expr {
            kind: ExprKind::Closure {
                symbol: symbol.clone(),
                captures,
                lent: vec![false; count],
            },
            ty,
        };
        let call = Expr {
            kind: ExprKind::Call {
                function,
                args,
                changed: None,
            },
            ty: result,
        };
        self.closures.push(Function {
            symbol,
            label: None,
            pos,
            locals,
            names,
            params: 1,
            changed_params: Vec::new(),
            taking: Vec::new(),
            lent: (1..=count).collect(),
            dropped: Vec::new(),
            result,
            method_of: None,
            struct_method: false,
            changing: false,
            body: Some(Block {
                drops: Vec::new(),
                lines: None,
                steps: Vec::new(),
                tail: Some(Box::new(call)),
            }),
            ready: false,
            shared: false,
            captures: Some((1..=count).collect()),
            foreign: None,
            import_c: None,
            asynchronous: false,
            on_use: false,
        });
        Ok(Expr {
            kind: ExprKind::Call {
                function: make,
                args: vec![work],
                changed: None,
            },
            ty: tables.signatures[make].result,
        })
    }
}
