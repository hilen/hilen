//! `print`: a value as text, in the form the source has for it, like
//! `Point { x: 3 y: 4 }` or `Rect(3 4)`. A text alone is written as it
//! is, and a text inside another value in quotes. A text with values in
//! braces is made the same way, into the text in place of the screen.

use std::iter::once;

use cranelift::prelude::{FloatCC, InstBuilder, Value};
use cranelift_module::{DataDescription, DataId, Module};

use super::{Frame, Generator};
use crate::{
    error::Error,
    typed::{Piece, Type, size},
};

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

    /// A text with values in braces. Each value is computed first, and
    /// then the pieces are written into the new text.
    pub(super) fn format(
        &mut self,
        pieces: &[Piece],
        frame: &mut Frame,
    ) -> Result<Vec<Value>, Error> {
        let mut computed = Vec::with_capacity(pieces.len());
        for piece in pieces {
            if let Piece::Value(expr) = piece {
                computed.push((expr.ty, self.operand(expr, frame)?));
            }
        }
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
            Type::Unit | Type::Unknown => {}
            Type::Real => {
                self.text(text, frame)?;
                text.clear();
                if let Some(real) = reals.next() {
                    self.call(self.write_real, &[real], frame);
                }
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
            Type::Struct(index) if !program.structs[index].cases.is_empty() => {
                let row: Vec<Value> = reals.take(size(&program.structs, ty)).collect();
                self.text(text, frame)?;
                text.clear();
                self.write_case(index, &row, frame)?;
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
                        text.push(' ');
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
    fn text(&mut self, text: &str, frame: &mut Frame) -> Result<(), Error> {
        if text.is_empty() {
            return Ok(());
        }
        let address = self.data_address(text, frame)?;
        self.call(self.write_text, &[address], frame);
        Ok(())
    }
}
