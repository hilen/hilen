mod flow;
mod heap;
mod inline;
mod kept;
mod keys;
mod place;
mod print;
mod text;

use std::{
    collections::HashMap,
    iter::{repeat_n, repeat_with},
};

use cranelift::{
    codegen::{control::ControlPlane, ir},
    prelude::{
        AbiParam, Configurable, FloatCC, FunctionBuilder, FunctionBuilderContext, InstBuilder,
        Signature, Value, Variable, settings, types,
    },
};
use cranelift_module::{DataId, FuncId, Linkage, Module, default_libcall_names};
use cranelift_object::{ObjectBuilder, ObjectModule};

pub use self::kept::{ENDING as KEPT_ENDING, Kept};
use self::{
    flow::Loop,
    heap::{Heap, Helpers, Kind, import},
    inline::{Inliner, callees_first, is_small},
    keys::KeyHelpers,
    text::TextCalls,
};
use crate::{
    ast::{BinaryOp, Comparison},
    error::Error,
    typed::{Block, Builtin, Expr, ExprKind, Function, Place, Program, Statement, Type, size},
};

/// What the code generator made of a build.
pub struct Compiled {
    /// The object file.
    pub object: Vec<u8>,
    /// Which functions are small enough to be taken into their callers, by
    /// their places in the program. A library ships the body of each of
    /// them.
    pub small: Vec<bool>,
    /// The build compiled a function and kept its code. A build that
    /// found the code of every function kept compiled none.
    pub stored: bool,
}

/// The object file of a build. `library` says a library is built: its
/// functions get symbols the programs that use it can call. `kept` is
/// where the code of each function is kept for the next build.
pub fn compile(program: &Program, library: bool, kept: Option<&Kept>) -> Result<Compiled, Error> {
    compile_watched(program, library, kept, |_, _| {})
}

/// Compiles a program and shows `watch` each function as it goes into the
/// object file, with the calls of small functions already replaced by their
/// bodies.
fn compile_watched(
    program: &Program,
    library: bool,
    kept: Option<&Kept>,
    watch: impl FnMut(&Function, &ir::Function),
) -> Result<Compiled, Error> {
    let mut module = new_module()?;
    let pow = declare(&mut module, POW, Linkage::Import, 2, 1)?;
    let print_real = declare(&mut module, PRINT_REAL, Linkage::Import, 1, 0)?;
    let write_real = declare(&mut module, WRITE_REAL, Linkage::Import, 1, 0)?;
    let mut runtime = vec![
        (POW, pow),
        (PRINT_REAL, print_real),
        (WRITE_REAL, write_real),
    ];
    let write_text = import(&mut module, &mut runtime, WRITE_TEXT, &[Kind::Address], &[])?;
    let heap = Heap::declare(&mut module, &mut runtime)?;
    let text = TextCalls::declare(&mut module, &mut runtime)?;
    let mut functions = Vec::with_capacity(program.functions.len());
    for function in &program.functions {
        let (params, results) = shape(program, function);
        let linkage = if function.ready {
            Linkage::Import
        } else if library && function.shared {
            Linkage::Export
        } else {
            Linkage::Local
        };
        let id = declare(&mut module, &function.symbol, linkage, params, results)?;
        functions.push(id);
    }
    let named = functions
        .iter()
        .zip(&program.functions)
        .map(|(id, function)| (function.symbol.as_str(), *id));
    let ids: HashMap<String, FuncId> = named
        .chain(runtime)
        .map(|(symbol, id)| (symbol.to_string(), id))
        .collect();
    let symbols = ids
        .iter()
        .map(|(symbol, id)| (id.as_u32(), symbol.clone()))
        .collect();
    let mut generator = Generator {
        module,
        program,
        functions,
        pow,
        print_real,
        write_real,
        write_text,
        texts: HashMap::new(),
        text_of: HashMap::new(),
        ids,
        symbols,
        kept,
        stored: false,
        heap,
        text,
        helpers: Helpers::new(),
        keys: KeyHelpers::new(),
    };
    let mut builder_context = FunctionBuilderContext::new();
    let small = generator.define_all(&mut builder_context, watch)?;
    generator.define_helpers(&mut builder_context)?;
    generator.define_key_helpers(&mut builder_context)?;
    if let Some(main) = program.main {
        generator.define_entry(main, &mut builder_context)?;
    }
    let stored = generator.stored;
    let object = generator.module.finish().emit().map_err(Error::backend)?;
    Ok(Compiled {
        object,
        small,
        stored,
    })
}

/// The functions every program can call that are no Math code: the power
/// of the C library, and the runtime that prints.
pub const POW: &str = "pow";
const PRINT_REAL: &str = "math_rt_print_real";
const WRITE_REAL: &str = "math_rt_write_real";
const WRITE_TEXT: &str = "math_rt_write_text";

fn new_module() -> Result<ObjectModule, Error> {
    let mut flags = settings::builder();
    flags.set("opt_level", "speed").map_err(Error::backend)?;
    flags.set("is_pic", "true").map_err(Error::backend)?;
    // A struct goes back to its caller as 1 real per field. Without this
    // setting cranelift refuses a function that gives back more reals
    // than the registers hold, 2 of them on x86-64.
    flags
        .set("enable_multi_ret_implicit_sret", "true")
        .map_err(Error::backend)?;
    let isa = cranelift_native::builder()
        .map_err(Error::backend)?
        .finish(settings::Flags::new(flags))
        .map_err(Error::backend)?;
    let builder =
        ObjectBuilder::new(isa, "math", default_libcall_names()).map_err(Error::backend)?;
    Ok(ObjectModule::new(builder))
}

/// How many reals a function takes and how many it gives back.
fn shape(program: &Program, function: &Function) -> (usize, usize) {
    let reals = |ty: &Type| size(&program.structs, *ty);
    let params = function.locals[..function.params].iter().map(reals).sum();
    let changed = if function.changing {
        function.locals.first().map_or(0, reals)
    } else {
        0
    };
    (params, changed + reals(&function.result))
}

fn real_signature(module: &ObjectModule, params: usize, results: usize) -> Signature {
    let mut signature = module.make_signature();
    let real = AbiParam::new(types::F64);
    signature.params.extend(repeat_n(real, params));
    signature.returns.extend(repeat_n(real, results));
    signature
}

fn declare(
    module: &mut ObjectModule,
    symbol: &str,
    linkage: Linkage,
    params: usize,
    results: usize,
) -> Result<FuncId, Error> {
    let signature = real_signature(module, params, results);
    module
        .declare_function(symbol, linkage, &signature)
        .map_err(Error::backend)
}

fn float_code(op: Comparison) -> FloatCC {
    match op {
        Comparison::Equal => FloatCC::Equal,
        Comparison::NotEqual => FloatCC::NotEqual,
        Comparison::Less => FloatCC::LessThan,
        Comparison::LessEqual => FloatCC::LessThanOrEqual,
        Comparison::Greater => FloatCC::GreaterThan,
        Comparison::GreaterEqual => FloatCC::GreaterThanOrEqual,
    }
}

fn refused() -> Error {
    Error::new("the code generator met code that the checker should have refused")
}

/// The function that is being built: its instructions, and a variable for
/// each real of each of its locals. A variable and not a fixed value, so
/// a local that 1 block of an `if` changes is read right after the `if`.
struct Frame<'a> {
    builder: FunctionBuilder<'a>,
    locals: Vec<Vec<Variable>>,
    /// The loops around the code that is being built, the innermost last.
    loops: Vec<Loop>,
}

impl Frame<'_> {
    fn variables(&mut self, count: usize) -> Vec<Variable> {
        (0..count)
            .map(|_| self.builder.declare_var(types::F64))
            .collect()
    }

    fn read(&mut self, variables: &[Variable]) -> Vec<Value> {
        variables
            .iter()
            .map(|variable| self.builder.use_var(*variable))
            .collect()
    }

    fn write(&mut self, variables: &[Variable], values: &[Value]) {
        for (variable, value) in variables.iter().zip(values) {
            self.builder.def_var(*variable, *value);
        }
    }
}

struct Generator<'a> {
    module: ObjectModule,
    program: &'a Program,
    /// The functions of the program in its own order.
    functions: Vec<FuncId>,
    pow: FuncId,
    print_real: FuncId,
    write_real: FuncId,
    write_text: FuncId,
    /// The pieces of text the object file holds, each of them once.
    texts: HashMap<String, DataId>,
    /// Each piece of text by the number the module gave it.
    text_of: HashMap<u32, String>,
    /// Every function the object file can name, by its symbol.
    ids: HashMap<String, FuncId>,
    /// The symbol of each of them, by the number the module gave it.
    symbols: HashMap<u32, String>,
    /// Where the code of each function is kept for the next build.
    kept: Option<&'a Kept<'a>>,
    /// The build compiled a function and kept its code.
    stored: bool,
    /// The functions of the runtime for arrays and dictionaries.
    heap: Heap,
    /// The functions of the runtime for texts and files.
    text: TextCalls,
    /// The functions that count the lists and texts inside 1 element of a
    /// list.
    helpers: Helpers,
    /// The functions that hash and compare the keys that hold a text.
    keys: KeyHelpers,
}

impl Generator<'_> {
    /// The code of a function, with every call in it still a call.
    fn build(
        &mut self,
        function: &Function,
        body: &Block,
        builder_context: &mut FunctionBuilderContext,
    ) -> Result<ir::Function, Error> {
        let (params, results) = shape(self.program, function);
        let mut code = ir::Function::new();
        code.signature = real_signature(&self.module, params, results);
        let mut builder = FunctionBuilder::new(&mut code, builder_context);
        let entry = builder.create_block();
        builder.append_block_params_for_function_params(entry);
        builder.switch_to_block(entry);
        builder.seal_block(entry);
        let mut given = builder.block_params(entry).to_vec().into_iter();
        let mut frame = Frame {
            builder,
            locals: Vec::with_capacity(function.locals.len()),
            loops: Vec::new(),
        };
        for (at, ty) in function.locals.iter().enumerate() {
            let variables = frame.variables(size(&self.program.structs, *ty));
            // A name of the body gets its value when the body reaches it.
            if at < function.params {
                let values: Vec<Value> = given.by_ref().take(variables.len()).collect();
                frame.write(&variables, &values);
            } else if self.counted(*ty) {
                // A local that holds a list is dropped at the end, also on
                // a way that never gave it a value. A list of address 0 is
                // none.
                let zeros: Vec<Value> = variables
                    .iter()
                    .map(|_| frame.builder.ins().f64const(0.0))
                    .collect();
                frame.write(&variables, &zeros);
            }
            frame.locals.push(variables);
        }
        let tail = self.block(body, &mut frame)?;
        // The struct of a changing method is read after the last value of
        // the body, which can change it too.
        let mut results = Vec::new();
        if function.changing
            && let Some(changed) = frame.locals.first().cloned()
        {
            results = frame.read(&changed);
        }
        results.extend(tail);
        // The parameters belong to the caller. Every other local is dropped.
        for (at, ty) in function.locals.iter().enumerate().skip(function.params) {
            if self.counted(*ty) {
                let variables = frame.locals[at].clone();
                let values = frame.read(&variables);
                self.release(*ty, &values, &mut frame);
            }
        }
        frame.builder.ins().return_(&results);
        frame.builder.finalize(self.module.target_config());
        Ok(code)
    }

    /// Puts every function the build makes into the object file. A call of
    /// a small function becomes the body of that function first, so a small
    /// function costs nothing at its calls. That holds for a small function
    /// of a library too: its body comes with the library, and only a call
    /// that stays a call goes to the code in the library file.
    fn define_all(
        &mut self,
        builder_context: &mut FunctionBuilderContext,
        mut watch: impl FnMut(&Function, &ir::Function),
    ) -> Result<Vec<bool>, Error> {
        let program = self.program;
        let places: HashMap<u32, usize> = self
            .functions
            .iter()
            .enumerate()
            .map(|(place, id)| (id.as_u32(), place))
            .collect();
        // The body of each small function that is done, as its callers
        // take it in.
        let mut small: Vec<Option<ir::Function>> =
            repeat_with(|| None).take(program.functions.len()).collect();
        let mut context = self.module.make_context();
        for index in callees_first(program) {
            let function = &program.functions[index];
            let Some(body) = &function.body else {
                continue;
            };
            context.func = self.build(function, body, builder_context)?;
            let inliner = Inliner {
                small: &small,
                places: &places,
            };
            context.inline(inliner).map_err(Error::backend)?;
            if is_small(&context.func) {
                // A body that stands in the place of a call has to be legal
                // code for the machine, and only this pass makes it so.
                context
                    .optimize(self.module.isa(), &mut ControlPlane::default())
                    .map_err(Error::backend)?;
                small[index] = Some(context.func.clone());
            }
            if !function.ready {
                watch(function, &context.func);
                let id = self.functions[index];
                let kept = self.kept_at(&context);
                let taken = match &kept {
                    Some(path) => self.take(id, path)?,
                    None => false,
                };
                if !taken {
                    self.module
                        .define_function(id, &mut context)
                        .map_err(Error::backend)?;
                    if let Some(path) = &kept {
                        self.keep(id, &context, path);
                    }
                }
            }
            self.module.clear_context(&mut context);
        }
        Ok(small.iter().map(Option::is_some).collect())
    }

    /// The `main` that the C runtime starts. It runs the `main` of the program
    /// and ends with the exit code 0.
    fn define_entry(
        &mut self,
        main: usize,
        builder_context: &mut FunctionBuilderContext,
    ) -> Result<(), Error> {
        let main = self.functions[main];
        let mut context = self.module.make_context();
        let mut signature = self.module.make_signature();
        signature.returns.push(AbiParam::new(types::I32));
        let id = self
            .module
            .declare_function("main", Linkage::Export, &signature)
            .map_err(Error::backend)?;
        context.func.signature = signature;
        let mut builder = FunctionBuilder::new(&mut context.func, builder_context);
        let entry = builder.create_block();
        builder.switch_to_block(entry);
        builder.seal_block(entry);
        let callee = self.module.declare_func_in_func(main, builder.func);
        builder.ins().call(callee, &[]);
        let status = builder.ins().iconst(types::I32, 0);
        builder.ins().return_(&[status]);
        builder.finalize(self.module.target_config());
        self.module
            .define_function(id, &mut context)
            .map_err(Error::backend)?;
        Ok(())
    }

    /// Runs the statements of a block and gives the reals of its value.
    fn block(&mut self, block: &Block, frame: &mut Frame) -> Result<Vec<Value>, Error> {
        for statement in &block.steps {
            match statement {
                Statement::Set { place, value } => {
                    let values = self.value(value, frame)?;
                    self.set(place, &values, frame)?;
                }
                Statement::Run(expr) => {
                    let values = self.value(expr, frame)?;
                    self.release(expr.ty, &values, frame);
                }
                Statement::Each {
                    element,
                    list,
                    body,
                } => self.each(*element, list, body, frame)?,
                Statement::While { condition, body } => self.repeat(condition, body, frame)?,
                Statement::For {
                    counter,
                    from,
                    to,
                    body,
                } => self.count(*counter, (from, to), body, frame)?,
                Statement::Break => self.leave(true, frame)?,
                Statement::Continue => self.leave(false, frame)?,
            }
        }
        match &block.tail {
            Some(tail) => self.value(tail, frame),
            None => Ok(Vec::new()),
        }
    }

    /// The reals of a value. A call that gives no value has none. A value
    /// that holds a list is a copy of its own, which the caller drops or
    /// gives to a place.
    fn value(&mut self, expr: &Expr, frame: &mut Frame) -> Result<Vec<Value>, Error> {
        Ok(match &expr.kind {
            ExprKind::Number(number) => vec![frame.builder.ins().f64const(*number)],
            ExprKind::Local(_) => {
                let values = self.borrowed(expr, frame).ok_or_else(refused)?;
                self.retain(expr.ty, &values, frame);
                values
            }
            ExprKind::Part { base, reals } => match self.borrowed(expr, frame) {
                Some(values) => {
                    self.retain(expr.ty, &values, frame);
                    values
                }
                None => {
                    let whole = self.value(base, frame)?;
                    let part = whole[reals.clone()].to_vec();
                    if self.counted(base.ty) {
                        self.retain(expr.ty, &part, frame);
                        self.release(base.ty, &whole, frame);
                    }
                    part
                }
            },
            ExprKind::Negate(inner) => {
                let inner = self.real(inner, frame)?;
                vec![frame.builder.ins().fneg(inner)]
            }
            ExprKind::Binary { op, left, right } => {
                let left = self.real(left, frame)?;
                let right = self.real(right, frame)?;
                match op {
                    BinaryOp::Add => vec![frame.builder.ins().fadd(left, right)],
                    BinaryOp::Subtract => vec![frame.builder.ins().fsub(left, right)],
                    BinaryOp::Multiply => vec![frame.builder.ins().fmul(left, right)],
                    BinaryOp::Divide => vec![frame.builder.ins().fdiv(left, right)],
                    BinaryOp::Power => self.call(self.pow, &[left, right], frame),
                }
            }
            ExprKind::Literal(fields) => {
                let mut parts = Vec::with_capacity(fields.len());
                for (start, field) in fields {
                    parts.push((*start, self.value(field, frame)?));
                }
                // The fields ran in the order of the source, and the struct
                // holds them in its own order.
                parts.sort_by_key(|(start, _)| *start);
                parts.into_iter().flat_map(|(_, reals)| reals).collect()
            }
            ExprKind::Call {
                function,
                args,
                changed,
            } => self.invoke(*function, args, changed.as_ref(), frame)?,
            ExprKind::Print(inner) => {
                let (values, owned) = self.operand(inner, frame)?;
                self.print(inner.ty, &values, frame)?;
                self.done_with(inner.ty, &values, owned, frame);
                Vec::new()
            }
            ExprKind::PrintText(text) => {
                self.print_text(text, frame)?;
                Vec::new()
            }
            ExprKind::Text(text) => self.text_value(text, frame)?,
            ExprKind::Format(pieces) => self.format(pieces, frame)?,
            ExprKind::Block(block) => self.block(block, frame)?,
            ExprKind::If {
                condition,
                then,
                otherwise,
            } => self.branch(condition, then, otherwise, expr.ty, frame)?,
            ExprKind::Compare { .. } | ExprKind::Not(_) | ExprKind::Logic { .. } => {
                self.boolean(expr, frame)?
            }
            ExprKind::Array(elements) => self.array(elements, expr.ty, frame)?,
            ExprKind::Dict(entries) => self.dict(entries, expr.ty, frame)?,
            ExprKind::Element { base, index } => self.item(base, index, expr.ty, frame)?,
            ExprKind::Value { base, key } => self.item(base, key, expr.ty, frame)?,
            ExprKind::Builtin {
                op: Builtin::Text(op),
                args,
                ..
            } => self.text_builtin(*op, args, expr.ty, frame)?,
            ExprKind::Builtin {
                op: Builtin::File(op),
                args,
                ..
            } => self.file_call(*op, args, expr.ty, frame)?,
            ExprKind::Builtin { op, args, changed } => {
                self.builtin(*op, args, changed.as_ref(), expr.ty, frame)?
            }
        })
    }

    /// A call of a function of the program. A value it takes from a local
    /// is lent to it, any other one is dropped after the call. The struct
    /// of a changing method goes in and comes back changed, so it is moved
    /// out of its place and back.
    fn invoke(
        &mut self,
        function: usize,
        args: &[Expr],
        changed: Option<&Place>,
        frame: &mut Frame,
    ) -> Result<Vec<Value>, Error> {
        let given = if changed.is_some() {
            args.get(1..).unwrap_or_default()
        } else {
            args
        };
        let mut values = Vec::new();
        let mut taken = Vec::new();
        for arg in given {
            // Beside a struct that changes, every value is a copy, so the
            // change cannot reach it.
            let (reals, owned) = if changed.is_some() {
                (self.value(arg, frame)?, true)
            } else {
                self.operand(arg, frame)?
            };
            values.extend(reals.iter().copied());
            if owned {
                taken.push((arg.ty, reals));
            }
        }
        let spot = match changed {
            Some(place) => {
                let spot = self.reach(place, false, frame)?;
                let mut receiver = self.read_spot(&spot, frame);
                receiver.extend(values);
                values = receiver;
                Some((spot, size(&self.program.structs, place.ty)))
            }
            None => None,
        };
        let mut results = self.call(self.functions[function], &values, frame);
        if let Some((spot, reals)) = spot {
            let rest = results.split_off(reals);
            self.write_spot(&spot, &results, frame);
            results = rest;
        }
        for (ty, reals) in taken {
            self.release(ty, &reals, frame);
        }
        Ok(results)
    }

    fn real(&mut self, expr: &Expr, frame: &mut Frame) -> Result<Value, Error> {
        self.value(expr, frame)?
            .first()
            .copied()
            .ok_or_else(refused)
    }

    fn call(&mut self, id: FuncId, args: &[Value], frame: &mut Frame) -> Vec<Value> {
        let callee = self.module.declare_func_in_func(id, frame.builder.func);
        let call = frame.builder.ins().call(callee, args);
        frame.builder.inst_results(call).to_vec()
    }
}

#[cfg(test)]
mod tests;
