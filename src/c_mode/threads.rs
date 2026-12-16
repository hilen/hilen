use super::{
    Writer,
    emit::{CExpr, Effect, Frame, Node, member},
    value::refused,
};
use crate::{
    error::Error,
    library::{shared_type, task_type},
    typed::{Expr, Type},
};

pub(super) fn shared_hook(symbol: &str) -> Option<(&str, &str, &str)> {
    let (class, method) = symbol.split_once('_')?;
    if !shared_type(class) || !matches!(method, "clone" | "drop") {
        return None;
    }
    let (runtime, field) = if class == "Atomic" {
        ("hilen_atomic", "value")
    } else if class == "MutexGuard" {
        ("hilen_guard", "state")
    } else if task_type(class) {
        ("hilen_task", "state")
    } else {
        ("hilen_shared", "state")
    };
    Some((runtime, method, field))
}

pub(super) fn atomic_operation(symbol: &str) -> bool {
    matches!(
        symbol,
        "Atomic_load" | "Atomic_store" | "Atomic_swap" | "Atomic_compare_exchange" | "Atomic_add"
    )
}

fn operation(
    symbol: &str,
    ptr: &str,
    ty: &str,
    args: &[String],
    f: &mut Frame,
) -> Result<String, Error> {
    Ok(match (symbol, args) {
        ("Atomic_load", []) => format!("atomic_load({ptr})"),
        ("Atomic_store", [value]) => format!("atomic_store({ptr}, ({value}))"),
        ("Atomic_swap", [value]) => format!("atomic_exchange({ptr}, ({value}))"),
        ("Atomic_add", [value]) if ty == "float" => format!("hilen_atomic_add_f32({ptr}, {value})"),
        ("Atomic_add", [value]) if ty == "double" => {
            format!("hilen_atomic_add_f64({ptr}, {value})")
        }
        ("Atomic_add", [value]) => format!("atomic_fetch_add({ptr}, {value})"),
        ("Atomic_compare_exchange", [expected, value]) => {
            let old = f.slot(ty, "previous", expected);
            format!("atomic_compare_exchange_strong({ptr}, &{old}, ({value}))")
        }
        _ => return Err(refused()),
    })
}

fn definition(head: String, mut frame: Frame) -> Node {
    Node::Nest {
        arms: vec![(head, frame.done())],
        effect: Effect::default(),
        mark: None,
        end: None,
    }
}

fn argument(ty: Type, name: &str) -> String {
    if ty == Type::Text {
        format!("{name}.view")
    } else {
        name.to_string()
    }
}

impl Writer<'_> {
    pub(super) fn local_atomic_call(
        &mut self,
        function: usize,
        local: usize,
        args: &[Expr],
        discard: bool,
        f: &mut Frame,
    ) -> Result<CExpr, Error> {
        let target = self.function_at(function);
        let symbol = target.import_c.as_deref().ok_or_else(refused)?;
        let Type::Struct(index) = f.types[local] else {
            return Err(refused());
        };
        let ty = self.c_type(self.program.structs[index].of[0]);
        let mut held = Vec::new();
        for arg in args {
            let value = self.value(arg, f)?;
            held.push(f.hold(value, ty.clone()));
        }
        let values = f.settle(held);
        let ptr = format!("&{}", f.locals[local]);
        let call = operation(symbol, &ptr, &ty, &values, f)?;
        if discard || target.result == Type::Unit {
            f.call(format!("{call};"));
            Ok(CExpr::none())
        } else {
            Ok(f.given(&self.c_type(target.result), &call))
        }
    }

    fn worker(&mut self, input: Type, work: Type, output: Type) -> Result<(String, Node), Error> {
        let Type::Function(made) = work else {
            return Err(refused());
        };
        let name = self.names.fresh("run_worker");
        let head = format!("static void {name}(void *input, void *work, void *output)");
        let mut f = Frame::new(self.names.clone(), usize::MAX);
        let arg = self.c_type(input);
        let callback = self.c_type(work);
        let result = self.c_type(output);
        f.line(format!("{arg} item = *({arg} *)input;"));
        f.line(format!("{callback} task = *({callback} *)work;"));
        let call = self.held_call("task", made, &[argument(input, "item")]);
        f.call(format!("*({result} *)output = {call};"));
        Ok((name, definition(head, f)))
    }

    pub(super) fn shared_function(
        &mut self,
        at: usize,
        symbol: &str,
        head: String,
        locals: &[(String, Type)],
    ) -> Result<Vec<Node>, Error> {
        let result = self.function_at(at).result;
        let mut nodes = Vec::new();
        let mut f = Frame::new(self.names.clone(), at);
        let (class, method) = symbol.split_once('_').ok_or_else(refused)?;
        let constructor = matches!(method, "spawn" | "new");
        let owner = if constructor { result } else { locals[0].1 };
        let Type::Struct(index) = owner else {
            return Err(refused());
        };
        let ty = *self.program.structs[index].of.first().ok_or_else(refused)?;
        let value = self.c_type(ty);
        let param = |i: usize| &locals[i].0;
        let address = |i: usize| {
            if self.is_view(at, i) {
                format!("&(Text){{ {}, 0 }}", param(i))
            } else {
                format!("&{}", param(i))
            }
        };
        if class == "Atomic" {
            if constructor {
                let handle = self.c_type(result);
                let live = self.live_name(index);
                f.call(format!(
                    "_Atomic({value}) *cell = hilen_atomic_alloc(sizeof(*cell));"
                ));
                f.call(format!("atomic_store(cell, {});", param(0)));
                f.line(format!(
                    "return ({handle}){{ .value = cell, .{live} = true }};"
                ));
            } else {
                let ptr = member(param(0), ".value");
                let args: Vec<_> = locals[1..].iter().map(|(name, _)| name.clone()).collect();
                let call = operation(symbol, &ptr, &value, &args, &mut f)?;
                let prefix = if result == Type::Unit { "" } else { "return " };
                f.call(format!("{prefix}{call};"));
            }
        } else if constructor {
            let call = match class {
                "Task" | "Future" | "DetachedTask" => {
                    let work = locals[0].1;
                    let Type::Function(made) = work else {
                        return Err(refused());
                    };
                    let run = self.names.fresh("run_task");
                    let head = format!("static void {run}(void *work, void *output)");
                    let mut frame = Frame::new(self.names.clone(), usize::MAX);
                    let callback = self.c_type(work);
                    frame.line(format!("{callback} task = *({callback} *)work;"));
                    let call = self.held_call("task", made, &[]);
                    let out = if ty == Type::Unit {
                        frame.call(format!("{call};"));
                        "nullptr".to_string()
                    } else {
                        frame.call(format!("*({value} *)output = {call};"));
                        format!("&{}", self.table_of(None, ty))
                    };
                    nodes.push(definition(head, frame));
                    let task = self.table_of(None, work);
                    let mode = match class {
                        "Task" => "HILEN_SCOPED",
                        "DetachedTask" => "HILEN_DETACHED",
                        _ => "HILEN_LAZY",
                    };
                    format!(
                        "hilen_task_new({mode}, &{task}, &{}, {out}, {run})",
                        param(0)
                    )
                }
                "Thread" => {
                    let input = locals[0].1;
                    let work = locals[1].1;
                    let ptr = address(0);
                    let (run, body) = self.worker(input, work, ty)?;
                    nodes.push(body);
                    let arg = self.table_of(None, input);
                    let task = self.table_of(None, work);
                    let out = self.table_of(None, ty);
                    format!(
                        "hilen_spawn(&{arg}, {ptr}, &{task}, &{}, &{out}, {run})",
                        param(1)
                    )
                }
                "Channel" => format!("hilen_channel(&{})", self.table_of(None, ty)),
                "Mutex" => {
                    let ptr = address(0);
                    format!("hilen_mutex(&{}, {ptr})", self.table_of(None, ty))
                }
                _ => return Err(refused()),
            };
            let made = format!(
                "({}){{ .state = {call}, .{} = true }}",
                self.c_type(result),
                self.live_name(index)
            );
            f.call(format!("return {made};"));
        } else {
            let id = format!("{}.state", param(0));
            match method {
                "lock" => {
                    let Type::Struct(lock) = result else {
                        return Err(refused());
                    };
                    f.call(format!("hilen_shared_clone({id});"));
                    f.line(format!(
                        "return ({}){{ .state = {id}, .{} = true }};",
                        self.c_type(result),
                        self.live_name(lock)
                    ));
                }
                "try_lock" | "join" | "await" if matches!(class, "Mutex" | "MutexLock") => {
                    let attempt = method == "try_lock";
                    let Type::Struct(owner) = result else {
                        return Err(refused());
                    };
                    let guard = if attempt {
                        self.program.structs[owner].of[0]
                    } else {
                        result
                    };
                    let Type::Struct(index) = guard else {
                        return Err(refused());
                    };
                    let wait = !attempt;
                    let interruptible = method == "await";
                    f.call(format!(
                        "int64_t held = hilen_guard({id}, {wait}, {interruptible});"
                    ));
                    let held = format!(
                        "({}){{ .state = held, .{} = held != 0 }}",
                        self.c_type(guard),
                        self.live_name(index)
                    );
                    if attempt {
                        let some = self.variant(result, 0, &[held]);
                        let none = self.variant(result, 1, &[]);
                        f.line(format!("return held ? {some} : {none};"));
                    } else {
                        f.line(format!("return {held};"));
                    }
                }
                "load" if class == "MutexGuard" => {
                    f.line(format!("{value} result = {{}};"));
                    f.call(format!("hilen_guard_load({id}, &result);"));
                    f.line("return result;");
                }
                "store" if class == "MutexGuard" => {
                    f.call(format!("hilen_guard_store({id}, {});", address(1)));
                }
                "finished" if class != "Thread" => {
                    f.call(format!("return hilen_task_finished({id});"))
                }
                "join" | "await" if class != "Thread" => {
                    let interruptible = method == "await";
                    if ty == Type::Unit {
                        f.call(format!("hilen_task_wait({id}, nullptr, {interruptible});"));
                    } else {
                        f.line(format!("{value} result = {{}};"));
                        f.call(format!("hilen_task_wait({id}, &result, {interruptible});"));
                        f.line("return result;");
                    }
                }
                "finished" => f.call(format!("return hilen_finished({id});")),
                "join" | "load" => {
                    let read = if method == "join" {
                        "hilen_join"
                    } else {
                        "hilen_mutex_load"
                    };
                    f.line(format!("{value} result = {{}};"));
                    f.call(format!("{read}({id}, &result);"));
                    f.line("return result;");
                }
                "update" => {
                    let Type::Function(made) = locals[1].1 else {
                        return Err(refused());
                    };
                    let read = if class == "MutexGuard" {
                        "hilen_guard_value"
                    } else {
                        "hilen_lock"
                    };
                    f.call(format!("{value} *slot = {read}({id});"));
                    f.line(format!("{value} old = *slot;"));
                    let call = self.held_call(param(1), made, &[argument(ty, "old")]);
                    f.call(format!("*slot = {call};"));
                    if class == "Mutex" {
                        f.call(format!("hilen_unlock({id});"));
                    }
                    self.release(ty, "old", &mut f);
                }
                "send" => f.call(format!("return hilen_send({id}, {});", address(1))),
                "close" => f.call(format!("hilen_close({id});")),
                "receive" | "try_receive" => {
                    let wait = method == "receive";
                    f.line(format!("{value} item = {{}};"));
                    let some = self.variant(result, 0, &["item".to_string()]);
                    let none = self.variant(result, 1, &[]);
                    f.call(format!(
                        "return hilen_receive({id}, &item, {wait}) ? {some} : {none};"
                    ));
                }
                _ => return Err(refused()),
            }
        }
        nodes.push(definition(head, f));
        Ok(nodes)
    }
}
