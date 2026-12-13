//! `random` and `seed`. The C runtime makes the numbers.

use cranelift::prelude::Value;
use cranelift_module::FuncId;
use cranelift_object::ObjectModule;

use super::{
    Frame, Generator,
    heap::{Arg, Named, import},
};
use crate::{error::Error, typed::Expr};

/// The functions of the C runtime for numbers of chance.
pub(super) struct RandomCalls {
    random: FuncId,
    seed: FuncId,
}

impl RandomCalls {
    pub(super) fn declare(module: &mut ObjectModule, named: &mut Named) -> Result<Self, Error> {
        Ok(Self {
            random: import(module, named, "math_rt_random", &[], &[Arg::Real])?,
            seed: import(module, named, "math_rt_seed", &[Arg::Whole], &[])?,
        })
    }
}

impl Generator<'_> {
    /// `random`, or with a value `seed` of that value, a `Z`.
    pub(super) fn chance(&mut self, args: &[Expr], frame: &mut Frame) -> Result<Vec<Value>, Error> {
        let Some(start) = args.first() else {
            return Ok(self.call(self.random.random, &[], frame));
        };
        let start = self.real(start, frame)?;
        self.call(self.random.seed, &[start], frame);
        Ok(Vec::new())
    }
}
