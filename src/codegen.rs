use std::{
    collections::HashMap,
    iter::{once, repeat_n},
};

use cranelift::{
    codegen::Context,
    prelude::{
        AbiParam, Configurable, FunctionBuilder, FunctionBuilderContext, InstBuilder, Signature,
        Value, settings, types,
    },
};
use cranelift_module::{DataDescription, DataId, FuncId, Linkage, Module, default_libcall_names};
use cranelift_object::{ObjectBuilder, ObjectModule};

use crate::{
    ast::BinaryOp,
    error::Error,
    typed::{Expr, ExprKind, Function, Program, Statement, Type, size},
};

pub fn compile(program: &Program) -> Result<Vec<u8>, Error> {
    let mut module = new_module()?;
    let pow = declare(&mut module, "pow", Linkage::Import, 2, 1)?;
    let print_real = declare(&mut module, "math_rt_print_real", Linkage::Import, 1, 0)?;
    let write_real = declare(&mut module, "math_rt_write_real", Linkage::Import, 1, 0)?;
    let mut takes_text = module.make_signature();
    let pointer = module.target_config().pointer_type();
    takes_text.params.push(AbiParam::new(pointer));
    let write_text = module
        .declare_function("math_rt_write_text", Linkage::Import, &takes_text)
        .map_err(Error::backend)?;
    let mut functions = Vec::with_capacity(program.functions.len());
    for function in &program.functions {
        let (params, results) = shape(program, function);
        let id = declare(
            &mut module,
            &function.symbol,
            Linkage::Local,
            params,
            results,
        )?;
        functions.push(id);
    }
    let mut generator = Generator {
        module,
        program,
        functions,
        pow,
        print_real,
        write_real,
        write_text,
        texts: HashMap::new(),
    };
    let mut context = generator.module.make_context();
    let mut builder_context = FunctionBuilderContext::new();
    for (index, function) in program.functions.iter().enumerate() {
        generator.define(function, index, &mut context, &mut builder_context)?;
    }
    generator.define_entry(&mut context, &mut builder_context)?;
    generator.module.finish().emit().map_err(Error::backend)
}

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

/// The function that is being built: its instructions, and the reals each
/// of its locals holds at this point of its body.
struct Frame<'a> {
    builder: FunctionBuilder<'a>,
    locals: Vec<Vec<Value>>,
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
}

impl Generator<'_> {
    fn define(
        &mut self,
        function: &Function,
        index: usize,
        context: &mut Context,
        builder_context: &mut FunctionBuilderContext,
    ) -> Result<(), Error> {
        let (params, results) = shape(self.program, function);
        context.func.signature = real_signature(&self.module, params, results);
        let mut builder = FunctionBuilder::new(&mut context.func, builder_context);
        let entry = builder.create_block();
        builder.append_block_params_for_function_params(entry);
        builder.switch_to_block(entry);
        builder.seal_block(entry);
        let mut given = builder.block_params(entry).to_vec().into_iter();
        let mut locals = Vec::with_capacity(function.locals.len());
        for (at, ty) in function.locals.iter().enumerate() {
            // A `let` or a `var` is empty until the body reaches it.
            let reals = if at < function.params {
                size(&self.program.structs, *ty)
            } else {
                0
            };
            locals.push(given.by_ref().take(reals).collect());
        }
        let mut frame = Frame { builder, locals };
        for statement in &function.body {
            match statement {
                Statement::Set { place, value } => {
                    let values = self.value(value, &mut frame)?;
                    let local = &mut frame.locals[place.local];
                    if local.is_empty() {
                        *local = values;
                    } else {
                        local[place.reals.clone()].copy_from_slice(&values);
                    }
                }
                Statement::Run(expr) => {
                    self.value(expr, &mut frame)?;
                }
            }
        }
        let mut results = Vec::new();
        if function.changing
            && let Some(changed) = frame.locals.first()
        {
            results.clone_from(changed);
        }
        if let Some(tail) = &function.tail {
            results.extend(self.value(tail, &mut frame)?);
        }
        frame.builder.ins().return_(&results);
        frame.builder.finalize(self.module.target_config());
        self.module
            .define_function(self.functions[index], context)
            .map_err(Error::backend)?;
        self.module.clear_context(context);
        Ok(())
    }

    /// The `main` that the C runtime starts. It runs the `main` of the program
    /// and ends with the exit code 0.
    fn define_entry(
        &mut self,
        context: &mut Context,
        builder_context: &mut FunctionBuilderContext,
    ) -> Result<(), Error> {
        let main = self.functions[self.program.main];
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
            .define_function(id, context)
            .map_err(Error::backend)?;
        self.module.clear_context(context);
        Ok(())
    }

    /// The reals of a value. A call that gives no value has none.
    fn value(&mut self, expr: &Expr, frame: &mut Frame) -> Result<Vec<Value>, Error> {
        Ok(match &expr.kind {
            ExprKind::Number(number) => vec![frame.builder.ins().f64const(*number)],
            ExprKind::Local(local) => frame.locals[*local].clone(),
            ExprKind::Part { base, reals } => self.value(base, frame)?[reals.clone()].to_vec(),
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
            } => {
                let mut values = Vec::new();
                for arg in args {
                    values.extend(self.value(arg, frame)?);
                }
                let mut results = self.call(self.functions[*function], &values, frame);
                if let Some(place) = changed {
                    let rest = results.split_off(place.reals.len());
                    frame.locals[place.local][place.reals.clone()].copy_from_slice(&results);
                    results = rest;
                }
                results
            }
            ExprKind::Print(inner) => {
                let values = self.value(inner, frame)?;
                self.print(inner.ty, &values, frame)?;
                Vec::new()
            }
        })
    }

    fn real(&mut self, expr: &Expr, frame: &mut Frame) -> Result<Value, Error> {
        self.value(expr, frame)?.first().copied().ok_or_else(|| {
            Error::new("the code generator met code that the checker should have refused")
        })
    }

    fn call(&mut self, id: FuncId, args: &[Value], frame: &mut Frame) -> Vec<Value> {
        let callee = self.module.declare_func_in_func(id, frame.builder.func);
        let call = frame.builder.ins().call(callee, args);
        frame.builder.inst_results(call).to_vec()
    }

    /// Prints a value and ends the line. A struct prints in the form the
    /// source has for it, like `Point { x: 3, y: 4 }`.
    fn print(&mut self, ty: Type, values: &[Value], frame: &mut Frame) -> Result<(), Error> {
        if ty == Type::Real {
            self.call(self.print_real, values, frame);
            return Ok(());
        }
        let mut text = String::new();
        self.write(ty, &mut values.iter().copied(), &mut text, frame)?;
        text.push('\n');
        self.text(&text, frame)
    }

    /// Writes a value with no end of line. The text between 2 reals waits
    /// in `text` and goes out as 1 piece.
    fn write(
        &mut self,
        ty: Type,
        reals: &mut impl Iterator<Item = Value>,
        text: &mut String,
        frame: &mut Frame,
    ) -> Result<(), Error> {
        let program = self.program;
        match ty {
            Type::Unit => {}
            Type::Real => {
                self.text(text, frame)?;
                text.clear();
                if let Some(real) = reals.next() {
                    self.call(self.write_real, &[real], frame);
                }
            }
            Type::Struct(index) => {
                let item = &program.structs[index];
                let (open, close) = if item.fields.is_empty() {
                    (" {", "}")
                } else {
                    (" { ", " }")
                };
                text.push_str(&item.name);
                text.push_str(open);
                for (at, field) in item.fields.iter().enumerate() {
                    if at > 0 {
                        text.push_str(", ");
                    }
                    text.push_str(&field.name);
                    text.push_str(": ");
                    self.write(field.ty, reals, text, frame)?;
                }
                text.push_str(close);
            }
        }
        Ok(())
    }

    /// Writes a piece of text.
    fn text(&mut self, text: &str, frame: &mut Frame) -> Result<(), Error> {
        if text.is_empty() {
            return Ok(());
        }
        let id = match self.texts.get(text) {
            Some(id) => *id,
            None => {
                let id = self
                    .module
                    .declare_anonymous_data(false, false)
                    .map_err(Error::backend)?;
                let mut data = DataDescription::new();
                // The C runtime reads a text up to its 0 byte.
                data.define(text.bytes().chain(once(0)).collect());
                self.module.define_data(id, &data).map_err(Error::backend)?;
                self.texts.insert(text.to_string(), id);
                id
            }
        };
        let global = self.module.declare_data_in_func(id, frame.builder.func);
        let pointer = self.module.target_config().pointer_type();
        let address = frame.builder.ins().symbol_value(pointer, global);
        self.call(self.write_text, &[address], frame);
        Ok(())
    }
}
