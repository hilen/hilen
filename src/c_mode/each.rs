use super::{
    Writer,
    emit::{CExpr, Frame, Loop, member, pointer},
    value::refused,
};
use crate::{
    error::Error,
    typed::{Block, Expr, Place, Type},
};

impl Writer<'_> {
    /// A `for .. in`. The array is computed once, and the local `element`
    /// gets each of its elements in turn.
    pub(super) fn each(
        &mut self,
        consuming: bool,
        element: usize,
        list: &Expr,
        body: &Block,
        f: &mut Frame,
    ) -> Result<(), Error> {
        let Type::Array(at) = list.ty else {
            return Err(refused());
        };
        let element_type = self.program.arrays[at];
        let (read, owned) = if consuming {
            (self.value(list, f)?, true)
        } else if self.viewable(list, [], &[body], f) {
            self.operand_read(list, f)?
        } else {
            self.operand(list, f)?
        };
        let read = if owned || !read.reads.is_empty() || read.memory {
            self.fixed(read, list.ty, "list", f)
        } else {
            read
        };
        // An array in a heap keeps the heap from a change while the loop
        // walks it.
        let holding = if Self::through_heap(list) {
            self.held_block(list, f)?
        } else {
            None
        };
        if let Some(block) = &holding {
            f.call(format!("{block}->busy += 1;"));
            f.holds.push(block.clone());
        }
        let count = f.temp("int64_t", "count", &member(&read.text, ".count"), false);
        let index = if consuming {
            f.slot("int64_t", "at", "0")
        } else {
            f.names.local("at")
        };
        let c_type = self.c_type(element_type);
        let place = Place {
            local: element,
            reals: 0..self.parts(f.types[element]),
            hops: Vec::new(),
            ty: f.types[element],
        };
        f.loops.push(Loop::Plain { exit: None });
        f.open();
        let item = CExpr::fixed(format!(
            "(({}){}.data)[{index}]",
            pointer(&c_type),
            read.text
        ));
        self.set_step(&place, item, true, f)?;
        if consuming {
            f.line(format!("{index}++;"));
            f.drains
                .push((element_type, read.text.clone(), index.clone()));
        }
        // An array of its own waits while the body runs, which can leave
        // the function.
        let waiting = f.waiting.len();
        if owned {
            f.waiting.push((list.ty, read.text.clone()));
        }
        self.block(body, f)?;
        f.waiting.truncate(waiting);
        let inside = f.close();
        let Some(Loop::Plain { exit }) = f.loops.pop() else {
            return Err(refused());
        };
        let head = if consuming {
            format!("while ({index} < {})", count.text)
        } else {
            format!(
                "for (int64_t {index} = 0; {index} < {}; {index}++)",
                count.text
            )
        };
        f.nest(vec![(head, inside)]);
        f.exit_label(exit);
        if let Some(block) = holding {
            f.holds.pop();
            f.call(format!("{block}->busy -= 1;"));
        }
        if consuming {
            f.drains.pop();
            self.drop_rest(element_type, &read.text, &index, f);
        }
        self.done_with(list.ty, &read.text, owned, f);
        Ok(())
    }

    pub(super) fn drop_rest(&mut self, ty: Type, list: &str, index: &str, f: &mut Frame) {
        let pointer = pointer(&self.c_type(ty));
        f.open();
        self.release(ty, &format!("(({pointer}){list}.data)[{index}]"), f);
        let lines = f.close();
        f.nest(vec![(
            format!("for (; {index} < {list}.count; {index}++)"),
            lines,
        )]);
        f.line(format!("{list}.count = 0;"));
    }
}
