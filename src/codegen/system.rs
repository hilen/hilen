//! `env`, `read_line`, `read_input`, `args` and `exit`, which the C runtime
//! does with the system. `eprint`, `expect`, and the `main` of a build of
//! the tests.

use cranelift::{
    codegen::ir::TrapCode,
    prelude::{
        AbiParam, FloatCC, FunctionBuilder, FunctionBuilderContext, InstBuilder, IntCC, Value,
        types,
    },
};
use cranelift_module::{FuncId, Linkage, Module};
use cranelift_object::ObjectModule;

use super::{
    Frame, Generator, float_code,
    heap::{Kind, Named, import},
    refused,
};
use crate::{
    ast::Comparison,
    builtins::{SystemGives, SystemOp},
    error::Error,
    typed::{Expr, ExprKind, Out, Test, Type, size},
};

/// The functions of the C runtime for the system, for stderr and for tests.
pub(super) struct SystemCalls {
    env: FuncId,
    read_line: FuncId,
    read_input: FuncId,
    args: FuncId,
    exit: FuncId,
    /// Keeps `argc` and `argv` of the C `main` for `args`.
    pub(super) keep_args: FuncId,
    /// The writes go to stderr until `error_end`.
    pub(super) error_begin: FuncId,
    error_end: FuncId,
    pub(super) expect_failed: FuncId,
    test_pick: FuncId,
}

impl SystemCalls {
    pub(super) fn declare(module: &mut ObjectModule, named: &mut Named) -> Result<Self, Error> {
        use Kind::{Address as A, Whole as W};
        let mut add = |symbol, params: &[Kind], results: &[Kind]| {
            import(module, named, symbol, params, results)
        };
        Ok(Self {
            env: add("math_rt_env", &[A], &[A])?,
            read_line: add("math_rt_read_line", &[], &[A])?,
            read_input: add("math_rt_read_input", &[], &[A])?,
            args: add("math_rt_args", &[], &[A])?,
            exit: add("math_rt_exit", &[W], &[])?,
            keep_args: add("math_rt_keep_args", &[W, A, W], &[])?,
            error_begin: add("math_rt_error_begin", &[], &[])?,
            error_end: add("math_rt_error_end", &[], &[])?,
            expect_failed: add("math_rt_expect_failed", &[], &[])?,
            test_pick: add("math_rt_test_pick", &[W, W, A], &[W])?,
        })
    }
}

impl Generator<'_> {
    /// A function of the system. The runtime gives the address of a new
    /// text or list, or NULL for a `None`.
    pub(super) fn system_call(
        &mut self,
        op: SystemOp,
        args: &[Expr],
        ty: Type,
        frame: &mut Frame,
    ) -> Result<Vec<Value>, Error> {
        let made = match op {
            SystemOp::Env => {
                let [name] = args else {
                    return Err(refused());
                };
                let (reals, owned) = self.operand(name, frame)?;
                let &[real] = reals.as_slice() else {
                    return Err(refused());
                };
                let pointer = self.pointer(real, frame);
                let made = self.call(self.system.env, &[pointer], frame)[0];
                self.done_with(name.ty, &reals, owned, frame);
                made
            }
            SystemOp::ReadLine => self.call(self.system.read_line, &[], frame)[0],
            SystemOp::ReadInput => self.call(self.system.read_input, &[], frame)[0],
            SystemOp::Args => self.call(self.system.args, &[], frame)[0],
            SystemOp::Exit => {
                let [code] = args else {
                    return Err(refused());
                };
                let real = self.real(code, frame)?;
                let bits = Self::bits(real, frame);
                self.call(self.system.exit, &[bits], frame);
                return Ok(Vec::new());
            }
        };
        let text = self.real_of(made, frame);
        if op.gives() != SystemGives::MaybeText {
            return Ok(vec![text]);
        }
        // `Some` is case 0 of `Option` and `None` case 1.
        let null = frame.builder.ins().icmp_imm_s(IntCC::Equal, made, 0);
        let some = frame.builder.ins().f64const(0.0);
        let none = frame.builder.ins().f64const(1.0);
        let mut row = vec![frame.builder.ins().select(null, none, some), text];
        let zero = frame.builder.ins().f64const(0.0);
        row.resize(size(&self.program.structs, ty).max(2), zero);
        Ok(row)
    }

    /// The writes go to the stream `out` from here on.
    pub(super) fn begin_out(&mut self, out: Out, frame: &mut Frame) {
        if out == Out::Stderr {
            self.call(self.system.error_begin, &[], frame);
        }
    }

    /// The writes go back to where they went before `begin_out`.
    pub(super) fn end_out(&mut self, out: Out, frame: &mut Frame) {
        if out == Out::Stderr {
            self.call(self.system.error_end, &[], frame);
        }
    }

    /// `expect`: when the condition does not hold, the message goes to
    /// stderr and the program ends. A comparison writes the values it
    /// computed behind the message.
    pub(super) fn expect(
        &mut self,
        condition: &Expr,
        message: &str,
        frame: &mut Frame,
    ) -> Result<(), Error> {
        if let ExprKind::Compare { first, links } = &condition.kind {
            return self.expect_chain(first, links, message, frame);
        }
        let holds = self.truth(condition, frame)?;
        self.fail_unless(holds, message, &[], false, frame)
    }

    /// `expect` of a comparison, like `a < b` or `0 <= x < 1`. Each value is
    /// computed once and kept for the message. The chain stops at the first
    /// pair that does not hold, so a value behind it is never computed.
    fn expect_chain(
        &mut self,
        first: &Expr,
        links: &[(Comparison, Expr)],
        message: &str,
        frame: &mut Frame,
    ) -> Result<(), Error> {
        let chain = links.len() > 1;
        let waiting = frame.waiting.len();
        let left = self.value(first, frame)?;
        self.wait(first.ty, &left, frame);
        let mut values = vec![(first.ty, left)];
        for (op, right) in links {
            let computed = self.value(right, frame)?;
            self.wait(right.ty, &computed, frame);
            values.push((right.ty, computed));
            let [.., (left_type, left), (right_type, right)] = values.as_slice() else {
                return Err(refused());
            };
            let holds = self.pair_holds(*op, (left, *left_type), (right, *right_type), frame)?;
            self.fail_unless(holds, message, &values, chain, frame)?;
        }
        frame.waiting.truncate(waiting);
        for (ty, reals) in &values {
            self.release(*ty, reals, frame);
        }
        Ok(())
    }

    /// Whether 2 values hold a sign, as a flag of the machine. Neither
    /// value is dropped.
    fn pair_holds(
        &mut self,
        op: Comparison,
        (left, left_type): (&[Value], Type),
        (right, right_type): (&[Value], Type),
        frame: &mut Frame,
    ) -> Result<Value, Error> {
        if left_type.is_number() {
            return self.number_holds(op, (left, left_type), (right, right_type), frame);
        }
        let (Some(&one), Some(&other)) = (left.first(), right.first()) else {
            return Err(refused());
        };
        Ok(if left_type == Type::Text {
            self.texts_hold(op, one, other, frame)
        } else {
            frame.builder.ins().fcmp(float_code(op), one, other)
        })
    }

    /// The `!` behind a value: the reals of what its `Some` or its `Ok`
    /// holds, a value of the type `ty`. Any other case writes `message`
    /// and the value to stderr and ends the program.
    pub(super) fn unwrap(
        &mut self,
        value: &Expr,
        option: bool,
        message: &str,
        ty: Type,
        frame: &mut Frame,
    ) -> Result<Vec<Value>, Error> {
        // A local or a field of it is read in place, and its part is a copy.
        // Any other value is a copy of its own, whose first case holds only
        // its part, so the part takes over what the whole holds.
        if let Some(whole) = self.borrowed(value, frame)? {
            let part = self.unwrapped_part(value, &whole, option, message, ty, frame)?;
            self.retain(ty, &part, frame);
            return Ok(part);
        }
        let whole = self.value(value, frame)?;
        self.unwrapped_part(value, &whole, option, message, ty, frame)
    }

    /// The reals of what the `Some` or the `Ok` of a value holds, whose
    /// reals are `whole`. Any other case writes `message` and the value to
    /// stderr and ends the program.
    pub(super) fn unwrapped_part(
        &mut self,
        value: &Expr,
        whole: &[Value],
        option: bool,
        message: &str,
        ty: Type,
        frame: &mut Frame,
    ) -> Result<Vec<Value>, Error> {
        let Some(&case) = whole.first() else {
            return Err(refused());
        };
        let zero = frame.builder.ins().f64const(0.0);
        let first = frame.builder.ins().fcmp(FloatCC::Equal, case, zero);
        let fail = frame.builder.create_block();
        let fine = frame.builder.create_block();
        frame.builder.ins().brif(first, fine, &[], fail, &[]);
        frame.builder.switch_to_block(fail);
        frame.builder.seal_block(fail);
        frame.builder.set_cold_block(fail);
        self.call(self.system.error_begin, &[], frame);
        self.text(message, frame)?;
        if option {
            self.text("`None`", frame)?;
        } else {
            self.write_inside(value.ty, whole, frame)?;
        }
        self.text("\n", frame)?;
        self.call(self.system.expect_failed, &[], frame);
        // The runtime ends the program, so nothing runs behind the call.
        frame.builder.ins().trap(TrapCode::unwrap_user(1));
        frame.builder.switch_to_block(fine);
        frame.builder.seal_block(fine);
        Ok(whole[1..1 + size(&self.program.structs, ty)].to_vec())
    }

    /// Ends the program when the flag does not hold, with the message of an
    /// `expect` on stderr. A comparison of 2 values writes them as left and
    /// right, a `chain` writes every value it computed.
    fn fail_unless(
        &mut self,
        holds: Value,
        message: &str,
        values: &[(Type, Vec<Value>)],
        chain: bool,
        frame: &mut Frame,
    ) -> Result<(), Error> {
        let fail = frame.builder.create_block();
        let fine = frame.builder.create_block();
        frame.builder.ins().brif(holds, fine, &[], fail, &[]);
        frame.builder.switch_to_block(fail);
        frame.builder.seal_block(fail);
        frame.builder.set_cold_block(fail);
        self.call(self.system.error_begin, &[], frame);
        self.text(message, frame)?;
        let count = values.len();
        for (at, (ty, reals)) in values.iter().enumerate() {
            let before = match (chain, at) {
                (false, 0) => ", left is ",
                (false, _) => ", right is ",
                (true, 0) => ", the values are ",
                (true, _) if at + 1 == count => " and ",
                (true, _) => ", ",
            };
            self.text(before, frame)?;
            self.write_inside(*ty, reals, frame)?;
        }
        self.text("\n", frame)?;
        self.call(self.system.expect_failed, &[], frame);
        // The runtime ends the program, so nothing runs behind the call.
        frame.builder.ins().trap(TrapCode::unwrap_user(1));
        frame.builder.switch_to_block(fine);
        frame.builder.seal_block(fine);
        Ok(())
    }

    /// The `main` of a build of the tests, which the C runtime starts.
    /// With no argument it lists the names of the tests, 1 on each line.
    /// With the number of a test it runs that test. It ends with the exit
    /// code 0.
    pub(super) fn define_tests_entry(
        &mut self,
        tests: &[Test],
        builder_context: &mut FunctionBuilderContext,
    ) -> Result<(), Error> {
        let pointer = self.module.target_config().pointer_type();
        let mut signature = self.module.make_signature();
        signature.params.push(AbiParam::new(types::I32));
        signature.params.push(AbiParam::new(pointer));
        signature.returns.push(AbiParam::new(types::I32));
        let id = self
            .module
            .declare_function("main", Linkage::Export, &signature)
            .map_err(Error::backend)?;
        let names: String = tests
            .iter()
            .map(|test| format!("{}\n", test.name))
            .collect();
        let listed = self.text_id(&names)?;
        let count = i64::try_from(tests.len()).map_err(|_| refused())?;
        let mut context = self.module.make_context();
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
        // The first argument is the number of the test, no argument of it.
        let keep = self
            .module
            .declare_func_in_func(self.system.keep_args, builder.func);
        let skip = builder.ins().iconst(types::I64, 1);
        builder.ins().call(keep, &[argc, argv, skip]);
        let count = builder.ins().iconst(types::I64, count);
        let pick = self
            .module
            .declare_func_in_func(self.system.test_pick, builder.func);
        let call = builder.ins().call(pick, &[count, argc, argv]);
        let picked = builder.inst_results(call)[0];
        let done = builder.create_block();
        let list = builder.create_block();
        let run = builder.create_block();
        let listing = builder.ins().icmp_imm_s(IntCC::Equal, picked, -1);
        builder.ins().brif(listing, list, &[], run, &[]);
        builder.switch_to_block(list);
        builder.seal_block(list);
        let global = self.module.declare_data_in_func(listed, builder.func);
        let address = builder.ins().symbol_value(pointer, global);
        let write = self
            .module
            .declare_func_in_func(self.write_text, builder.func);
        builder.ins().call(write, &[address]);
        builder.ins().jump(done, &[]);
        builder.switch_to_block(run);
        builder.seal_block(run);
        for (number, test) in (0_i64..).zip(tests) {
            let this = builder.create_block();
            let next = builder.create_block();
            let picks = builder.ins().icmp_imm_s(IntCC::Equal, picked, number);
            builder.ins().brif(picks, this, &[], next, &[]);
            builder.switch_to_block(this);
            builder.seal_block(this);
            let function = self.functions[test.function].ok_or_else(refused)?;
            let callee = self.module.declare_func_in_func(function, builder.func);
            builder.ins().call(callee, &[]);
            builder.ins().jump(done, &[]);
            builder.switch_to_block(next);
            builder.seal_block(next);
        }
        builder.ins().jump(done, &[]);
        builder.switch_to_block(done);
        builder.seal_block(done);
        let status = builder.ins().iconst(types::I32, 0);
        builder.ins().return_(&[status]);
        builder.finalize(self.module.target_config());
        self.module
            .define_function(id, &mut context)
            .map_err(Error::backend)?;
        Ok(())
    }
}
