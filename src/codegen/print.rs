//! `print`: a value as text, in the form the source has for it, like
//! `Point { x: 3 y: 4 }` or `Rect(3 4)`. A text alone is written as it
//! is, and a text inside another value in quotes. A heap is its type and
//! its value in braces, like `Heap<Point> { x: 3 y: 4 }`. A text with values in
//! braces is made the same way, into the text in place of the screen.

use std::{collections::HashMap, iter::once};

use cranelift::{
    codegen::ir,
    prelude::{AbiParam, FloatCC, FunctionBuilder, FunctionBuilderContext, InstBuilder, Value},
};
use cranelift_module::{DataDescription, DataId, FuncId, Linkage, Module};

use super::{Frame, Generator, blocks::Way, refused};
use crate::{
    error::Error,
    typed::{Piece, Type, size},
};

/// The functions that write a struct which holds itself, like one with an
/// array of itself. The code that writes a value stands in place, and for
/// such a struct it would never end, so the struct inside itself is
/// written by a call.
pub(super) struct Writers {
    by_struct: HashMap<usize, FuncId>,
    /// The structs in the order their functions were declared. Each
    /// still needs its code.
    order: Vec<usize>,
    /// The structs whose code in place is being made, the outermost first.
    open: Vec<usize>,
}

impl Writers {
    pub(super) fn new() -> Self {
        Self {
            by_struct: HashMap::new(),
            order: Vec::new(),
            open: Vec::new(),
        }
    }
}

impl Generator<'_> {
    /// Prints a value and ends the line.
    pub(super) fn print(
        &mut self,
        ty: Type,
        values: &[Value],
        frame: &mut Frame,
    ) -> Result<(), Error> {
        if ty == Type::Real {
            self.call(self.print_real, values, frame);
            return Ok(());
        }
        self.write_alone(ty, values, frame)?;
        self.text("\n", frame)
    }

    /// Writes a value that stands alone: a text as it is, any other value
    /// the way `print` writes it.
    fn write_alone(&mut self, ty: Type, values: &[Value], frame: &mut Frame) -> Result<(), Error> {
        if ty == Type::Text {
            let Some(&real) = values.first() else {
                return Ok(());
            };
            let pointer = self.pointer(real, frame);
            self.call(self.text.write, &[pointer], frame);
            return Ok(());
        }
        let mut text = String::new();
        self.write(ty, &mut values.iter().copied(), &mut text, frame)?;
        self.text(&text, frame)
    }

    /// Writes a value the way `print` writes it inside another value: a
    /// text in quotes.
    pub(super) fn write_inside(
        &mut self,
        ty: Type,
        values: &[Value],
        frame: &mut Frame,
    ) -> Result<(), Error> {
        let mut text = String::new();
        self.write(ty, &mut values.iter().copied(), &mut text, frame)?;
        self.text(&text, frame)
    }

    /// A text with values in braces. Each value is computed first, and
    /// then the pieces are written into the new text.
    pub(super) fn format(
        &mut self,
        pieces: &[Piece],
        frame: &mut Frame,
    ) -> Result<Vec<Value>, Error> {
        let mut computed = Vec::with_capacity(pieces.len());
        let waiting = frame.waiting.len();
        for piece in pieces {
            if let Piece::Value(expr) = piece {
                let (reals, owned) = self.operand(expr, frame)?;
                if owned {
                    self.wait(expr.ty, &reals, frame);
                }
                computed.push((expr.ty, (reals, owned)));
            }
        }
        frame.waiting.truncate(waiting);
        self.call(self.text.begin, &[], frame);
        let mut values = computed.iter();
        for piece in pieces {
            match piece {
                Piece::Letters(letters) => self.text(letters, frame)?,
                Piece::Value(_) => {
                    if let Some((ty, (reals, _))) = values.next() {
                        self.write_alone(*ty, reals, frame)?;
                    }
                }
            }
        }
        let made = self.call(self.text.end, &[], frame)[0];
        for (ty, (reals, owned)) in computed {
            self.done_with(ty, &reals, owned, frame);
        }
        Ok(vec![self.real_of(made, frame)])
    }

    /// Prints a text and ends the line.
    pub(super) fn print_text(&mut self, text: &str, frame: &mut Frame) -> Result<(), Error> {
        self.text(&format!("{text}\n"), frame)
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
            Type::Unit | Type::Unknown | Type::Open(_) | Type::Meta(_) | Type::Args(_) => {}
            Type::Real | Type::Float32 | Type::Whole(_) => {
                self.text(text, frame)?;
                text.clear();
                self.write_number(ty, reals, frame);
            }
            Type::Bool => {
                self.text(text, frame)?;
                text.clear();
                if let Some(real) = reals.next() {
                    self.write_bool(real, frame)?;
                }
            }
            Type::Text => {
                self.text(text, frame)?;
                text.clear();
                if let Some(real) = reals.next() {
                    let pointer = self.pointer(real, frame);
                    self.call(self.text.quoted, &[pointer], frame);
                }
            }
            Type::Array(_) | Type::Dict(_) => {
                self.text(text, frame)?;
                text.clear();
                if let Some(real) = reals.next() {
                    self.write_list(ty, real, frame)?;
                }
            }
            Type::Heap(at) => {
                if let Some(real) = reals.next() {
                    let inner = program.heaps[at];
                    let address = self.block_value(real, Way::Owner, false, inner, frame)?;
                    let row = self.load(address, size(&program.structs, inner), frame);
                    let label = program.written(ty);
                    match inner {
                        Type::Struct(index)
                            if program.structs[index].text.is_none()
                                && program.structs[index].cases.is_empty() =>
                        {
                            self.write_struct(index, &label, &mut row.into_iter(), text, frame)?;
                        }
                        _ => {
                            text.push_str(&label);
                            text.push_str(" { ");
                            self.write(inner, &mut row.into_iter(), text, frame)?;
                            text.push_str(" }");
                        }
                    }
                }
            }
            // A `Weak` is never followed, so 2 values that point to each
            // other are written once. It tells only if its value is there.
            Type::Weak(_) => {
                if let Some(real) = reals.next() {
                    self.text(text, frame)?;
                    text.clear();
                    let alive = self.weak_alive(real, frame);
                    let there = frame.builder.create_block();
                    let gone = frame.builder.create_block();
                    let after = frame.builder.create_block();
                    frame.builder.ins().brif(alive, there, &[], gone, &[]);
                    frame.builder.switch_to_block(there);
                    frame.builder.seal_block(there);
                    self.text(&program.written(ty), frame)?;
                    frame.builder.ins().jump(after, &[]);
                    frame.builder.switch_to_block(gone);
                    frame.builder.seal_block(gone);
                    self.text(&format!("{} empty", program.written(ty)), frame)?;
                    frame.builder.ins().jump(after, &[]);
                    frame.builder.switch_to_block(after);
                    frame.builder.seal_block(after);
                }
            }
            // A function and a handle have no form a program could write
            // again, so the type stands for them.
            Type::Function(_) | Type::Handle(_) => {
                if reals.next().is_some() {
                    text.push_str(&program.written(ty));
                }
            }
            Type::Struct(index) if program.structs[index].text.is_some() => {
                let row: Vec<Value> = reals.take(size(&program.structs, ty)).collect();
                self.text(text, frame)?;
                text.clear();
                self.write_by_method(index, &row, frame)?;
            }
            Type::Struct(index) => {
                let item = &program.structs[index];
                let label = if item.cases.is_empty() {
                    item.name.as_str()
                } else {
                    ""
                };
                self.write_struct(index, label, reals, text, frame)?;
            }
        }
        Ok(())
    }

    /// Writes a struct behind `label`, its name or the type of the heap
    /// that holds it, or the value of an enum. A struct inside itself is
    /// written by a call.
    fn write_struct(
        &mut self,
        index: usize,
        label: &str,
        reals: &mut impl Iterator<Item = Value>,
        text: &mut String,
        frame: &mut Frame,
    ) -> Result<(), Error> {
        text.push_str(label);
        if self.writers.open.contains(&index) || self.writers.by_struct.contains_key(&index) {
            let row: Vec<Value> = reals
                .take(size(&self.program.structs, Type::Struct(index)))
                .collect();
            self.text(text, frame)?;
            text.clear();
            let place = self.in_memory(&row, frame);
            let writer = self.writer(index)?;
            self.call(writer, &[place], frame);
            return Ok(());
        }
        self.writers.open.push(index);
        let written = self.write_body(index, reals, text, frame);
        self.writers.open.pop();
        written
    }

    /// Writes the value of an enum, or the fields of a struct in braces.
    fn write_body(
        &mut self,
        index: usize,
        reals: &mut impl Iterator<Item = Value>,
        text: &mut String,
        frame: &mut Frame,
    ) -> Result<(), Error> {
        let program = self.program;
        let item = &program.structs[index];
        if !item.cases.is_empty() {
            let row: Vec<Value> = reals
                .take(size(&program.structs, Type::Struct(index)))
                .collect();
            self.text(text, frame)?;
            text.clear();
            return self.write_case(index, &row, frame);
        }
        let (open, close) = if item.fields.is_empty() {
            (" {", "}")
        } else {
            (" { ", " }")
        };
        text.push_str(open);
        // The live mark of a struct with a `drop` is no field.
        if item.live {
            reals.next();
        }
        for (at, field) in item.fields.iter().enumerate() {
            if at > 0 {
                text.push(' ');
            }
            text.push_str(&field.name);
            text.push_str(": ");
            self.write(field.ty, reals, text, frame)?;
        }
        text.push_str(close);
        Ok(())
    }

    /// Writes a struct with its method `text`. The text is written as it
    /// is, also inside another value, and freed then. While the method
    /// runs, its writes go where they go outside a text that is made.
    fn write_by_method(
        &mut self,
        index: usize,
        row: &[Value],
        frame: &mut Frame,
    ) -> Result<(), Error> {
        let function = self.program.structs[index].text.ok_or_else(refused)?;
        self.call(self.text.pause, &[], frame);
        let id = self.functions[function].ok_or_else(refused)?;
        let made = self.call(id, row, frame);
        self.call(self.text.resume, &[], frame);
        let &[real] = made.as_slice() else {
            return Err(refused());
        };
        let pointer = self.pointer(real, frame);
        self.call(self.text.write, &[pointer], frame);
        self.release(Type::Text, &[real], frame);
        Ok(())
    }

    /// The function that writes the struct at `index` of the list, which
    /// takes the address of its reals.
    fn writer(&mut self, index: usize) -> Result<FuncId, Error> {
        if let Some(id) = self.writers.by_struct.get(&index) {
            return Ok(*id);
        }
        let symbol = format!("math_write_{}", self.writers.order.len());
        let mut signature = self.module.make_signature();
        signature.params.push(AbiParam::new(self.address()));
        let id = self
            .module
            .declare_function(&symbol, Linkage::Local, &signature)
            .map_err(Error::backend)?;
        self.ids.insert(symbol.clone(), id);
        self.symbols.insert(id.as_u32(), symbol);
        self.writers.by_struct.insert(index, id);
        self.writers.order.push(index);
        Ok(id)
    }

    /// Makes the code of every function that writes a struct. The code of
    /// one can ask for another, so the list is read by its places.
    pub(super) fn define_writers(
        &mut self,
        builder_context: &mut FunctionBuilderContext,
    ) -> Result<(), Error> {
        let mut done = 0;
        while done < self.writers.order.len() {
            let index = self.writers.order[done];
            let id = self.writers.by_struct[&index];
            let mut context = self.module.make_context();
            context.func.signature = self.module.make_signature();
            context
                .func
                .signature
                .params
                .push(AbiParam::new(self.address()));
            self.writer_code(&mut context.func, index, builder_context)?;
            self.module
                .define_function(id, &mut context)
                .map_err(Error::backend)?;
            done += 1;
        }
        Ok(())
    }

    fn writer_code(
        &mut self,
        code: &mut ir::Function,
        index: usize,
        builder_context: &mut FunctionBuilderContext,
    ) -> Result<(), Error> {
        let mut builder = FunctionBuilder::new(code, builder_context);
        let entry = builder.create_block();
        builder.append_block_params_for_function_params(entry);
        builder.switch_to_block(entry);
        builder.seal_block(entry);
        let address = builder.block_params(entry)[0];
        let mut frame = Frame::plain(builder);
        let reals = size(&self.program.structs, Type::Struct(index));
        let values = self.load(address, reals, &mut frame);
        let mut text = String::new();
        self.write_body(index, &mut values.into_iter(), &mut text, &mut frame)?;
        self.text(&text, &mut frame)?;
        frame.builder.ins().return_(&[]);
        frame.builder.finalize(self.module.target_config());
        Ok(())
    }

    /// Writes the value of an enum: its case, and its values in `()`. Which
    /// case it is shows only when the program runs, so each case has a
    /// block of its own, and the number in `row[0]` picks it.
    fn write_case(&mut self, index: usize, row: &[Value], frame: &mut Frame) -> Result<(), Error> {
        let cases = &self.program.structs[index].cases;
        let Some((&number, values)) = row.split_first() else {
            return Ok(());
        };
        let after = frame.builder.create_block();
        let mut wanted = 0.0;
        for (at, case) in cases.iter().enumerate() {
            let here = frame.builder.create_block();
            // The last case is the one left when no case before it was.
            let next = if at + 1 < cases.len() {
                let next = frame.builder.create_block();
                let tried = frame.builder.ins().f64const(wanted);
                let holds = frame.builder.ins().fcmp(FloatCC::Equal, number, tried);
                frame.builder.ins().brif(holds, here, &[], next, &[]);
                Some(next)
            } else {
                frame.builder.ins().jump(here, &[]);
                None
            };
            wanted += 1.0;
            frame.builder.switch_to_block(here);
            frame.builder.seal_block(here);
            let mut piece = case.name.clone();
            if !case.data.is_empty() {
                piece.push('(');
                let mut reals = values.iter().copied();
                for (place, ty) in case.data.iter().enumerate() {
                    if place > 0 {
                        piece.push(' ');
                    }
                    self.write(*ty, &mut reals, &mut piece, frame)?;
                }
                piece.push(')');
            }
            self.text(&piece, frame)?;
            frame.builder.ins().jump(after, &[]);
            if let Some(next) = next {
                frame.builder.switch_to_block(next);
                frame.builder.seal_block(next);
            }
        }
        frame.builder.switch_to_block(after);
        frame.builder.seal_block(after);
        Ok(())
    }

    /// Writes an array like `[3 1 4]`, or a dictionary like
    /// `[V4: 32 V6: 128]`, and `[:]` when it is empty. A loop of the
    /// program writes the elements, so each one goes out as it comes.
    fn write_list(&mut self, ty: Type, real: Value, frame: &mut Frame) -> Result<(), Error> {
        let program = self.program;
        let list = self.pointer(real, frame);
        self.text("[", frame)?;
        match ty {
            Type::Array(at) => {
                let element = program.arrays[at];
                let reals = size(&program.structs, element);
                self.over(list, frame, |generator, address, index, frame| {
                    generator.gap(index, frame)?;
                    let values = generator.load(address, reals, frame);
                    let mut piece = String::new();
                    generator.write(element, &mut values.into_iter(), &mut piece, frame)?;
                    generator.text(&piece, frame)
                })?;
            }
            Type::Dict(at) => {
                let (key, value) = program.dicts[at];
                let structs = &program.structs;
                let (key_reals, value_reals) = (size(structs, key), size(structs, value));
                let keys = self.call(self.heap.dict_keys, &[list], frame)[0];
                let count = self.call(self.heap.count, &[keys], frame)[0];
                let zero = frame.builder.ins().f64const(0.0);
                let empty = frame.builder.ins().fcmp(FloatCC::Equal, count, zero);
                self.text_if(empty, ":", frame)?;
                self.over(keys, frame, |generator, address, index, frame| {
                    generator.gap(index, frame)?;
                    let values = generator.load(address, key_reals, frame);
                    let mut piece = String::new();
                    generator.write(key, &mut values.into_iter(), &mut piece, frame)?;
                    piece.push_str(": ");
                    generator.text(&piece, frame)?;
                    let found = generator.call(generator.heap.dict_at, &[list, address], frame)[0];
                    let values = generator.load(found, value_reals, frame);
                    let mut piece = String::new();
                    generator.write(value, &mut values.into_iter(), &mut piece, frame)?;
                    generator.text(&piece, frame)
                })?;
                self.call(self.heap.release, &[keys], frame);
            }
            _ => {}
        }
        self.text("]", frame)
    }

    /// The space in front of every element but the first one, the one at
    /// index 0.
    fn gap(&mut self, index: Value, frame: &mut Frame) -> Result<(), Error> {
        let zero = frame.builder.ins().f64const(0.0);
        let later = frame.builder.ins().fcmp(FloatCC::GreaterThan, index, zero);
        self.text_if(later, " ", frame)
    }

    /// Writes a piece of text when `holds`, a flag of the machine, is 1.
    fn text_if(&mut self, holds: Value, piece: &str, frame: &mut Frame) -> Result<(), Error> {
        let yes = frame.builder.create_block();
        let after = frame.builder.create_block();
        frame.builder.ins().brif(holds, yes, &[], after, &[]);
        frame.builder.switch_to_block(yes);
        frame.builder.seal_block(yes);
        self.text(piece, frame)?;
        frame.builder.ins().jump(after, &[]);
        frame.builder.switch_to_block(after);
        frame.builder.seal_block(after);
        Ok(())
    }

    /// Writes `true` or `false`. Which one shows only when the program
    /// runs, so each has a block of its own.
    fn write_bool(&mut self, real: Value, frame: &mut Frame) -> Result<(), Error> {
        let zero = frame.builder.ins().f64const(0.0);
        let holds = frame.builder.ins().fcmp(FloatCC::NotEqual, real, zero);
        let yes = frame.builder.create_block();
        let no = frame.builder.create_block();
        let after = frame.builder.create_block();
        frame.builder.ins().brif(holds, yes, &[], no, &[]);
        for (block, word) in [(yes, "true"), (no, "false")] {
            frame.builder.switch_to_block(block);
            frame.builder.seal_block(block);
            self.text(word, frame)?;
            frame.builder.ins().jump(after, &[]);
        }
        frame.builder.switch_to_block(after);
        frame.builder.seal_block(after);
        Ok(())
    }

    /// The piece of data that holds a text, made when the object file does
    /// not have it yet.
    pub(super) fn text_id(&mut self, text: &str) -> Result<DataId, Error> {
        if let Some(id) = self.texts.get(text) {
            return Ok(*id);
        }
        let id = self
            .module
            .declare_anonymous_data(false, false)
            .map_err(Error::backend)?;
        let mut data = DataDescription::new();
        // The C runtime reads a text up to its 0 byte.
        data.define(text.bytes().chain(once(0)).collect());
        self.module.define_data(id, &data).map_err(Error::backend)?;
        self.texts.insert(text.to_string(), id);
        self.text_of.insert(id.as_u32(), text.to_string());
        Ok(id)
    }

    /// The address of the piece of data that holds a text.
    pub(super) fn data_address(&mut self, text: &str, frame: &mut Frame) -> Result<Value, Error> {
        let id = self.text_id(text)?;
        let global = self.module.declare_data_in_func(id, frame.builder.func);
        let pointer = self.module.target_config().pointer_type();
        Ok(frame.builder.ins().symbol_value(pointer, global))
    }

    /// Writes a piece of text.
    pub(super) fn text(&mut self, text: &str, frame: &mut Frame) -> Result<(), Error> {
        if text.is_empty() {
            return Ok(());
        }
        let address = self.data_address(text, frame)?;
        self.call(self.write_text, &[address], frame);
        Ok(())
    }
}
