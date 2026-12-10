//! `clock`, `sleep`, `now` and `time`. The C runtime reads the clocks of
//! the system.

use cranelift::prelude::Value;
use cranelift_module::FuncId;
use cranelift_object::ObjectModule;

use super::{
    Frame, Generator,
    heap::{Kind, Named, import},
    refused,
};
use crate::{
    error::Error,
    typed::{Expr, TimeOp},
};

/// The functions of the C runtime for time.
pub(super) struct TimeCalls {
    clock: FuncId,
    sleep: FuncId,
    now: FuncId,
    zone: FuncId,
    local: FuncId,
}

impl TimeCalls {
    pub(super) fn declare(module: &mut ObjectModule, named: &mut Named) -> Result<Self, Error> {
        use Kind::{Real as R, Whole as W};
        let mut add = |symbol, params: &[Kind], results: &[Kind]| {
            import(module, named, symbol, params, results)
        };
        Ok(Self {
            clock: add("math_rt_clock", &[], &[R])?,
            sleep: add("math_rt_sleep", &[R], &[])?,
            now: add("math_rt_now", &[], &[W])?,
            zone: add("math_rt_zone", &[W], &[W])?,
            local: add("math_rt_local", &[W, W, W, W, W, W], &[W])?,
        })
    }
}

impl Generator<'_> {
    pub(super) fn time_call(
        &mut self,
        op: TimeOp,
        args: &[Expr],
        frame: &mut Frame,
    ) -> Result<Vec<Value>, Error> {
        match op {
            TimeOp::Clock => Ok(self.call(self.time.clock, &[], frame)),
            TimeOp::Sleep => {
                let [seconds] = args else {
                    return Err(refused());
                };
                let seconds = self.real(seconds, frame)?;
                self.call(self.time.sleep, &[seconds], frame);
                Ok(Vec::new())
            }
            TimeOp::Now => {
                let stamp = self.call(self.time.now, &[], frame);
                self.time_at(&stamp, frame)
            }
            TimeOp::Local => {
                let mut parts = Vec::with_capacity(args.len());
                for arg in args {
                    let real = self.real(arg, frame)?;
                    parts.push(Self::bits(real, frame));
                }
                let stamp = self.call(self.time.local, &parts, frame);
                self.time_at(&stamp, frame)
            }
        }
    }

    /// The reals of a `Time` at the milliseconds `stamp`: the stamp, then
    /// the zone of this place at that moment.
    fn time_at(&mut self, stamp: &[Value], frame: &mut Frame) -> Result<Vec<Value>, Error> {
        let &[stamp] = stamp else {
            return Err(refused());
        };
        let zone = self.call(self.time.zone, &[stamp], frame);
        let &[zone] = zone.as_slice() else {
            return Err(refused());
        };
        Ok(vec![Self::slot(stamp, frame), Self::slot(zone, frame)])
    }
}
