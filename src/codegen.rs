use std::{collections::HashMap, iter::repeat_n};

use cranelift::{
    codegen::Context,
    prelude::{
        AbiParam, Configurable, FunctionBuilder, FunctionBuilderContext, InstBuilder, Signature,
        Value, settings, types,
    },
};
use cranelift_module::{FuncId, Linkage, Module, default_libcall_names};
use cranelift_object::{ObjectBuilder, ObjectModule};

use crate::{
    ast::{BinaryOp, Expr, ExprKind, Function, Program, Type},
    check::PRINT,
    error::{Error, Pos},
};

type Scope<'a> = HashMap<&'a str, Value>;

pub fn compile(program: &Program) -> Result<Vec<u8>, Error> {
    let mut module = new_module()?;
    let pow = declare(&mut module, "pow", Linkage::Import, 2, Type::Real)?;
    let print = declare(
        &mut module,
        "math_rt_print_real",
        Linkage::Import,
        1,
        Type::Unit,
    )?;
    let mut functions = HashMap::from([(PRINT, print)]);
    for function in &program.functions {
        // The prefix keeps a function named like a C library one, `exit` or `pow`,
        // from taking the place of that one at link time.
        let symbol = format!("math_fn_{}", function.name);
        let id = declare(
            &mut module,
            &symbol,
            Linkage::Local,
            function.params.len(),
            function.result,
        )?;
        functions.insert(function.name.as_str(), id);
    }
    let mut generator = Generator {
        module,
        functions,
        pow,
    };
    let mut context = generator.module.make_context();
    let mut builder_context = FunctionBuilderContext::new();
    for function in &program.functions {
        generator.define(function, &mut context, &mut builder_context)?;
    }
    generator.define_entry(&mut context, &mut builder_context)?;
    generator.module.finish().emit().map_err(Error::backend)
}

fn new_module() -> Result<ObjectModule, Error> {
    let mut flags = settings::builder();
    flags.set("opt_level", "speed").map_err(Error::backend)?;
    flags.set("is_pic", "true").map_err(Error::backend)?;
    let isa = cranelift_native::builder()
        .map_err(Error::backend)?
        .finish(settings::Flags::new(flags))
        .map_err(Error::backend)?;
    let builder =
        ObjectBuilder::new(isa, "math", default_libcall_names()).map_err(Error::backend)?;
    Ok(ObjectModule::new(builder))
}

fn real_signature(module: &ObjectModule, params: usize, result: Type) -> Signature {
    let mut signature = module.make_signature();
    signature
        .params
        .extend(repeat_n(AbiParam::new(types::F64), params));
    if result == Type::Real {
        signature.returns.push(AbiParam::new(types::F64));
    }
    signature
}

fn declare(
    module: &mut ObjectModule,
    symbol: &str,
    linkage: Linkage,
    params: usize,
    result: Type,
) -> Result<FuncId, Error> {
    let signature = real_signature(module, params, result);
    module
        .declare_function(symbol, linkage, &signature)
        .map_err(Error::backend)
}

fn unchecked(pos: Pos) -> Error {
    Error::at(
        pos,
        "the code generator met code that the checker should have refused",
    )
}

struct Generator<'a> {
    module: ObjectModule,
    functions: HashMap<&'a str, FuncId>,
    pow: FuncId,
}

impl Generator<'_> {
    fn define(
        &mut self,
        function: &Function,
        context: &mut Context,
        builder_context: &mut FunctionBuilderContext,
    ) -> Result<(), Error> {
        let Some(&id) = self.functions.get(function.name.as_str()) else {
            return Err(unchecked(function.pos));
        };
        context.func.signature =
            real_signature(&self.module, function.params.len(), function.result);
        let mut builder = FunctionBuilder::new(&mut context.func, builder_context);
        let entry = builder.create_block();
        builder.append_block_params_for_function_params(entry);
        builder.switch_to_block(entry);
        builder.seal_block(entry);
        let values = builder.block_params(entry).to_vec();
        let scope: Scope = function
            .params
            .iter()
            .map(|param| param.name.as_str())
            .zip(values)
            .collect();
        for statement in &function.body.statements {
            self.value(statement, &scope, &mut builder)?;
        }
        match (&function.body.tail, function.result) {
            (Some(tail), Type::Real) => {
                let result = self.real(tail, &scope, &mut builder)?;
                builder.ins().return_(&[result]);
            }
            (Some(tail), Type::Unit) => {
                self.value(tail, &scope, &mut builder)?;
                builder.ins().return_(&[]);
            }
            (None, Type::Unit) => {
                builder.ins().return_(&[]);
            }
            (None, Type::Real) => return Err(unchecked(function.body.end)),
        }
        builder.finalize(self.module.target_config());
        self.module
            .define_function(id, context)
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
        let Some(&main) = self.functions.get("main") else {
            return Err(Error::new("no `main` function"));
        };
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

    /// Gives no value for a call of a function without a result, like `print`.
    fn value(
        &mut self,
        expr: &Expr,
        scope: &Scope,
        builder: &mut FunctionBuilder,
    ) -> Result<Option<Value>, Error> {
        let value = match &expr.kind {
            ExprKind::Number(number) => builder.ins().f64const(*number),
            ExprKind::Variable(name) => *scope
                .get(name.as_str())
                .ok_or_else(|| unchecked(expr.pos))?,
            ExprKind::Negate(inner) => {
                let inner = self.real(inner, scope, builder)?;
                builder.ins().fneg(inner)
            }
            ExprKind::Binary { op, left, right } => {
                let left = self.real(left, scope, builder)?;
                let right = self.real(right, scope, builder)?;
                match op {
                    BinaryOp::Add => builder.ins().fadd(left, right),
                    BinaryOp::Subtract => builder.ins().fsub(left, right),
                    BinaryOp::Multiply => builder.ins().fmul(left, right),
                    BinaryOp::Divide => builder.ins().fdiv(left, right),
                    BinaryOp::Power => self
                        .call(self.pow, &[left, right], builder)
                        .ok_or_else(|| unchecked(expr.pos))?,
                }
            }
            ExprKind::Call { name, args } => {
                let Some(&id) = self.functions.get(name.as_str()) else {
                    return Err(unchecked(expr.pos));
                };
                let mut values = Vec::with_capacity(args.len());
                for arg in args {
                    values.push(self.real(arg, scope, builder)?);
                }
                return Ok(self.call(id, &values, builder));
            }
        };
        Ok(Some(value))
    }

    fn real(
        &mut self,
        expr: &Expr,
        scope: &Scope,
        builder: &mut FunctionBuilder,
    ) -> Result<Value, Error> {
        self.value(expr, scope, builder)?
            .ok_or_else(|| unchecked(expr.pos))
    }

    fn call(&mut self, id: FuncId, args: &[Value], builder: &mut FunctionBuilder) -> Option<Value> {
        let callee = self.module.declare_func_in_func(id, builder.func);
        let call = builder.ins().call(callee, args);
        builder.inst_results(call).first().copied()
    }
}
