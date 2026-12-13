//! The code of each function of a build, and where it goes: into the
//! object file, and into the callers of a small function.

use std::{collections::HashMap, iter::repeat_with};

use cranelift::{
    codegen::{control::ControlPlane, ir},
    prelude::{AbiParam, FunctionBuilder, FunctionBuilderContext, InstBuilder, Value, types},
};
use cranelift_module::{Linkage, Module};

use super::{
    Exit, Frame, Generator,
    inline::{Inliner, callees_first, is_small},
    kinds_signature,
    parts::zero,
    refused, refused_code, shape, wrong_code,
};
use crate::{
    error::Error,
    typed::{Block, Function},
};

impl Generator<'_> {
    /// The code of a function, with every call in it still a call.
    fn build(
        &mut self,
        function: &Function,
        body: &Block,
        builder_context: &mut FunctionBuilderContext,
    ) -> Result<ir::Function, Error> {
        let (params, wanted) = shape(self.program, function);
        let mut code = ir::Function::new();
        code.signature = kinds_signature(&self.module, &params, &wanted);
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
            waiting: Vec::new(),
            holds: Vec::new(),
            exit: Some(Exit {
                locals: function.locals.clone(),
                owned: (0..function.locals.len())
                    .map(|at| function.drops_last(at))
                    .collect(),
                lent: (0..function.locals.len())
                    .map(|at| function.lent.contains(&at))
                    .collect(),
                changing: function.changing,
                result: function.result,
            }),
        };
        for (at, ty) in function.locals.iter().enumerate() {
            let variables = self.variables(*ty, &mut frame);
            // A name of the body gets its value when the body reaches it.
            if at < function.params {
                let values: Vec<Value> = given.by_ref().take(variables.len()).collect();
                // A changed parameter the function does not take is a copy
                // of its own.
                let values =
                    if function.changed_params.contains(&at) && !function.taking.contains(&at) {
                        self.cloned(*ty, &values, &mut frame)
                    } else {
                        values
                    };
                frame.write(&variables, &values);
            } else if self.counted(*ty) {
                // A local that holds a list is dropped at the end, also on
                // a way that never gave it a value. A list of address 0 is
                // none.
                let zeros = self.zeros(*ty, &mut frame);
                frame.write(&variables, &zeros);
            }
            frame.locals.push(variables);
        }
        self.take_copies(function, &mut frame);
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
        // A body that ends with a `return` has left already. The code
        // here never runs then, and gives zeros to be whole.
        if results.len() < wanted.len() {
            results = wanted.iter().map(|kind| zero(*kind, &mut frame)).collect();
        }
        // A parameter the body never changes belongs to the caller. Every
        // other local is dropped, the ones of the blocks at their ends.
        for (at, ty) in function.locals.iter().enumerate() {
            if function.drops_last(at) && self.counted(*ty) {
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
    pub(super) fn define_all(
        &mut self,
        builder_context: &mut FunctionBuilderContext,
        mut watch: impl FnMut(&Function, &ir::Function),
    ) -> Result<Vec<bool>, Error> {
        let program = self.program;
        let places: HashMap<u32, usize> = self
            .functions
            .iter()
            .enumerate()
            .filter_map(|(place, id)| Some(((*id)?.as_u32(), place)))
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
            context
                .inline(inliner)
                .map_err(|error| wrong_code(error, &context.func))?;
            if is_small(&context.func) {
                // A body that stands in the place of a call has to be legal
                // code for the machine, and only this pass makes it so.
                context
                    .optimize(self.module.isa(), &mut ControlPlane::default())
                    .map_err(|error| wrong_code(error, &context.func))?;
                small[index] = Some(context.func.clone());
            }
            if !function.ready {
                watch(function, &context.func);
                let id = self.functions[index].ok_or_else(refused)?;
                let kept = self.kept_at(&context);
                let taken = match &kept {
                    Some(path) => self.take(id, path)?,
                    None => false,
                };
                if !taken {
                    self.module
                        .define_function(id, &mut context)
                        .map_err(|error| refused_code(error, &context.func))?;
                    if let Some(path) = &kept {
                        self.keep(id, &context, path);
                    }
                }
            }
            self.module.clear_context(&mut context);
        }
        Ok(small.iter().map(Option::is_some).collect())
    }

    /// The `main` that the C runtime starts. It keeps the arguments for
    /// `args`, runs the `main` of the program and ends with the exit code 0.
    pub(super) fn define_entry(
        &mut self,
        main: usize,
        builder_context: &mut FunctionBuilderContext,
    ) -> Result<(), Error> {
        let main = self.functions[main].ok_or_else(refused)?;
        let pointer = self.module.target_config().pointer_type();
        let mut context = self.module.make_context();
        let mut signature = self.module.make_signature();
        signature.params.push(AbiParam::new(types::I32));
        signature.params.push(AbiParam::new(pointer));
        signature.returns.push(AbiParam::new(types::I32));
        let id = self
            .module
            .declare_function("main", Linkage::Export, &signature)
            .map_err(Error::backend)?;
        context.func.signature = signature;
        let mut builder = FunctionBuilder::new(&mut context.func, builder_context);
        let entry = builder.create_block();
        builder.append_block_params_for_function_params(entry);
        builder.switch_to_block(entry);
        builder.seal_block(entry);
        let &[argc, argv] = builder.block_params(entry) else {
            return Err(refused());
        };
        let argc = builder.ins().sextend(types::I64, argc);
        let skip = builder.ins().iconst(types::I64, 0);
        let keep = self
            .module
            .declare_func_in_func(self.system.keep_args, builder.func);
        builder.ins().call(keep, &[argc, argv, skip]);
        let callee = self.module.declare_func_in_func(main, builder.func);
        builder.ins().call(callee, &[]);
        let status = builder.ins().iconst(types::I32, 0);
        builder.ins().return_(&[status]);
        builder.finalize(self.module.target_config());
        self.module
            .define_function(id, &mut context)
            .map_err(|error| refused_code(error, &context.func))?;
        Ok(())
    }
}
