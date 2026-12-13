//! Texts. A text is the address of a text of the C runtime, which counts
//! the values that use it. 2 values share a
//! text with no copy, and only `+=` on a text that 1 value holds changes
//! it. And the file functions, which take texts.

use cranelift::prelude::{InstBuilder, IntCC, Value, types};
use cranelift_module::FuncId;
use cranelift_object::ObjectModule;

use super::{
    Frame, Generator,
    heap::{Arg, Named, import},
    number::int_code,
    refused,
};
use crate::{
    ast::Comparison,
    builtins::{FileOp, Gives},
    error::Error,
    meta::Known,
    typed::{Expr, ExprKind, Place, TextOp, Type},
};

/// The functions of the C runtime for texts and files.
pub(super) struct TextCalls {
    pub(super) retain: FuncId,
    pub(super) release: FuncId,
    new: FuncId,
    pub(super) begin: FuncId,
    pub(super) end: FuncId,
    pub(super) pause: FuncId,
    pub(super) resume: FuncId,
    /// Writes a text as it is.
    pub(super) write: FuncId,
    /// Writes a text in quotes, the way the source writes it.
    pub(super) quoted: FuncId,
    /// 1 when 2 texts have the same letters, else 0.
    pub(super) same: FuncId,
    /// The order of 2 texts: -1 when the first goes in front, 0 when they
    /// are the same, else 1.
    order: FuncId,
    count: FuncId,
    empty: FuncId,
    join: FuncId,
    number: FuncId,
    lines: FuncId,
    words: FuncId,
    split: FuncId,
    trim: FuncId,
    contains: FuncId,
    starts_with: FuncId,
    ends_with: FuncId,
    size: FuncId,
    byte: FuncId,
    part: FuncId,
    letter: FuncId,
    append: FuncId,
    append_bytes: FuncId,
    is: FuncId,
    pub(super) mix_real: FuncId,
    pub(super) mix_text: FuncId,
    pub(super) same_real: FuncId,
    pub(super) same_text: FuncId,
    /// A copy of a text of C, NULL for NULL.
    pub(super) of_c: FuncId,
    /// The file functions in the order of `FileOp::ALL`.
    files: Vec<FuncId>,
}

impl TextCalls {
    /// Declares the runtime functions for texts and files in the module,
    /// and notes them in `named`.
    pub(super) fn declare(module: &mut ObjectModule, named: &mut Named) -> Result<Self, Error> {
        use Arg::{Address as A, Real as R, Whole as W};
        let mut add = |symbol, params: &[Arg], results: &[Arg]| {
            import(module, named, symbol, params, results)
        };
        let mut calls = Self {
            retain: add("math_rt_text_retain", &[A], &[])?,
            release: add("math_rt_text_release", &[A], &[])?,
            new: add("math_rt_text_new", &[A, A], &[A])?,
            begin: add("math_rt_begin", &[], &[])?,
            end: add("math_rt_end", &[], &[A])?,
            pause: add("math_rt_pause", &[], &[])?,
            resume: add("math_rt_resume", &[], &[])?,
            write: add("math_rt_write_string", &[A], &[])?,
            quoted: add("math_rt_write_quoted", &[A], &[])?,
            same: add("math_rt_text_same", &[A, A], &[W])?,
            order: add("math_rt_text_order", &[A, A], &[W])?,
            count: add("math_rt_text_count", &[A], &[W])?,
            empty: add("math_rt_text_empty", &[A], &[W])?,
            join: add("math_rt_text_join", &[A, A], &[A])?,
            number: add("math_rt_text_number", &[A, A], &[])?,
            lines: add("math_rt_text_lines", &[A], &[A])?,
            words: add("math_rt_text_words", &[A], &[A])?,
            split: add("math_rt_text_split", &[A, A], &[A])?,
            trim: add("math_rt_text_trim", &[A], &[A])?,
            contains: add("math_rt_text_contains", &[A, A], &[W])?,
            starts_with: add("math_rt_text_starts_with", &[A, A], &[W])?,
            ends_with: add("math_rt_text_ends_with", &[A, A], &[W])?,
            size: add("math_rt_text_size", &[A], &[W])?,
            byte: add("math_rt_text_byte", &[A, W], &[W])?,
            part: add("math_rt_text_part", &[A, W, W], &[A])?,
            letter: add("math_rt_text_letter", &[W], &[A])?,
            append: add("math_rt_text_append", &[A, A], &[A])?,
            append_bytes: add("math_rt_text_append_bytes", &[A, A, A], &[A])?,
            is: add("math_rt_text_is", &[A, A, A], &[W])?,
            mix_real: add("math_rt_mix_real", &[W, R], &[W])?,
            mix_text: add("math_rt_mix_text", &[W, A], &[W])?,
            same_real: add("math_rt_same_real", &[R, R], &[W])?,
            same_text: add("math_rt_same_text", &[A, A], &[W])?,
            of_c: add("math_rt_text_of_c", &[A], &[A])?,
            files: Vec::with_capacity(FileOp::ALL.len()),
        };
        for op in FileOp::ALL {
            // Each value is a text, and a call that can fail writes its
            // `Result` at 1 address more.
            let mut params = vec![A; op.params().len()];
            let results: &[Arg] = if op.gives() == Gives::Bool {
                &[W]
            } else {
                params.push(A);
                &[]
            };
            calls.files.push(add(file_symbol(op), &params, results)?);
        }
        Ok(calls)
    }
}

/// The parts of a value a call takes, and whether it is a copy of its own.
type Operand = (Vec<Value>, bool);

/// The letters of a text in quotes, or of a text the checker knows.
pub(super) fn letters_of(expr: &Expr) -> Option<&str> {
    match &expr.kind {
        ExprKind::Text(letters) | ExprKind::Known(Known::Text(letters)) => Some(letters),
        _ => None,
    }
}

/// The symbol of the runtime function of a file function.
fn file_symbol(op: FileOp) -> &'static str {
    match op {
        FileOp::Read => "math_rt_read_file",
        FileOp::Write => "math_rt_write_file",
        FileOp::Append => "math_rt_append_file",
        FileOp::Exists => "math_rt_file_exists",
        FileOp::Remove => "math_rt_remove_file",
        FileOp::ReadFolder => "math_rt_read_folder",
        FileOp::MakeFolder => "math_rt_make_folder",
        FileOp::RemoveFolder => "math_rt_remove_folder",
        FileOp::FolderExists => "math_rt_folder_exists",
        FileOp::Rename => "math_rt_rename",
        FileOp::Copy => "math_rt_copy_file",
    }
}

impl Generator<'_> {
    /// A text in quotes: a new text with the letters of the piece of data
    /// that holds them.
    pub(super) fn text_value(
        &mut self,
        text: &str,
        frame: &mut Frame,
    ) -> Result<Vec<Value>, Error> {
        let letters = self.data_address(text, frame)?;
        let length = frame
            .builder
            .ins()
            .iconst(types::I64, i64::try_from(text.len()).unwrap_or(i64::MAX));
        Ok(self.call(self.text.new, &[letters, length], frame))
    }

    /// The values a built in call takes, each with whether it is a copy of
    /// its own, and the address each holds.
    fn texts_of(
        &mut self,
        args: &[Expr],
        frame: &mut Frame,
    ) -> Result<(Vec<Operand>, Vec<Value>), Error> {
        let mut operands = Vec::with_capacity(args.len());
        let mut pointers = Vec::with_capacity(args.len());
        let waiting = frame.waiting.len();
        for arg in args {
            let (values, owned) = self.operand(arg, frame)?;
            let Some(&pointer) = values.first() else {
                return Err(refused());
            };
            if owned {
                self.wait(arg.ty, &values, frame);
            }
            pointers.push(pointer);
            operands.push((values, owned));
        }
        frame.waiting.truncate(waiting);
        Ok((operands, pointers))
    }

    /// Drops the values a built in call took that were copies of their own.
    fn done_with_all(&mut self, args: &[Expr], operands: Vec<Operand>, frame: &mut Frame) {
        for (arg, (values, owned)) in args.iter().zip(operands) {
            self.done_with(arg.ty, &values, owned, frame);
        }
    }

    /// The `Option` or `Result` a runtime function writes at an address:
    /// the parts of a value of the type `ty`.
    fn written(
        &mut self,
        function: FuncId,
        pointers: &[Value],
        ty: Type,
        frame: &mut Frame,
    ) -> Vec<Value> {
        let out = self.stack_room(ty, frame);
        let mut args = pointers.to_vec();
        args.push(out);
        self.call(function, &args, frame);
        self.load(ty, out, frame)
    }

    /// The `Bool` of a runtime function that gives 1 or 0.
    fn yes_no(answer: Value, frame: &mut Frame) -> Value {
        frame.builder.ins().ireduce(types::I8, answer)
    }

    /// A built in method of a text, or `+` of 2 texts. The text is the
    /// first value.
    pub(super) fn text_builtin(
        &mut self,
        op: TextOp,
        args: &[Expr],
        ty: Type,
        frame: &mut Frame,
    ) -> Result<Vec<Value>, Error> {
        if matches!(op, TextOp::Byte | TextOp::Part | TextOp::Letter) {
            return self.text_places(op, args, frame);
        }
        let (operands, pointers) = self.texts_of(args, frame)?;
        let calls = &self.text;
        let function = match op {
            TextOp::Count => calls.count,
            TextOp::Empty => calls.empty,
            TextOp::Number => calls.number,
            TextOp::Lines => calls.lines,
            TextOp::Words => calls.words,
            TextOp::Trim => calls.trim,
            TextOp::Split => calls.split,
            TextOp::Contains => calls.contains,
            TextOp::StartsWith => calls.starts_with,
            TextOp::EndsWith => calls.ends_with,
            TextOp::Join => calls.join,
            TextOp::Size => calls.size,
            TextOp::Byte | TextOp::Part | TextOp::Letter | TextOp::Append => {
                return Err(refused());
            }
        };
        let result = match op {
            TextOp::Count
            | TextOp::Size
            | TextOp::Lines
            | TextOp::Words
            | TextOp::Trim
            | TextOp::Split
            | TextOp::Join => self.call(function, &pointers, frame),
            TextOp::Empty | TextOp::Contains | TextOp::StartsWith | TextOp::EndsWith => {
                let answer = self.call(function, &pointers, frame)[0];
                vec![Self::yes_no(answer, frame)]
            }
            TextOp::Number => self.written(function, &pointers, ty, frame),
            TextOp::Byte | TextOp::Part | TextOp::Letter | TextOp::Append => {
                return Err(refused());
            }
        };
        self.done_with_all(args, operands, frame);
        Ok(result)
    }

    /// `+=` of a text: the runtime takes the text of the place over and
    /// gives the text the place holds from then on. A text in quotes adds
    /// its bytes from the data of the program, with no text made for it.
    pub(super) fn text_append(
        &mut self,
        args: &[Expr],
        place: &Place,
        frame: &mut Frame,
    ) -> Result<Vec<Value>, Error> {
        let [piece] = args else {
            return Err(refused());
        };
        if let Some(letters) = letters_of(piece) {
            let length = i64::try_from(letters.len()).map_err(|_| refused())?;
            let bytes = if letters.is_empty() {
                frame.builder.ins().iconst(types::I64, 0)
            } else {
                self.data_address(letters, frame)?
            };
            let length = frame.builder.ins().iconst(types::I64, length);
            let spot = self.reach(place, false, frame)?;
            let old = self.read_spot(&spot, frame);
            let grown = self.call(self.text.append_bytes, &[old[0], bytes, length], frame);
            self.write_spot(&spot, &grown, frame);
            return Ok(Vec::new());
        }
        let (held, owned) = self.operand(piece, frame)?;
        let waiting = frame.waiting.len();
        if owned {
            self.wait(piece.ty, &held, frame);
        }
        let spot = self.reach(place, false, frame)?;
        let old = self.read_spot(&spot, frame);
        let grown = self.call(self.text.append, &[old[0], held[0]], frame);
        self.write_spot(&spot, &grown, frame);
        frame.waiting.truncate(waiting);
        self.done_with(piece.ty, &held, owned, frame);
        Ok(Vec::new())
    }

    /// `byte(at)` and `part(from, to)` of a text, and `letter(code)`. Each
    /// number goes to the runtime as a whole number, which it checks.
    fn text_places(
        &mut self,
        op: TextOp,
        args: &[Expr],
        frame: &mut Frame,
    ) -> Result<Vec<Value>, Error> {
        if op == TextOp::Letter {
            let [code] = args else {
                return Err(refused());
            };
            let code = self.index(code, frame)?;
            return Ok(self.call(self.text.letter, &[code], frame));
        }
        let [text, places @ ..] = args else {
            return Err(refused());
        };
        let (held, owned) = self.operand(text, frame)?;
        let waiting = frame.waiting.len();
        if owned {
            self.wait(text.ty, &held, frame);
        }
        let mut values = vec![held[0]];
        for place in places {
            values.push(self.index(place, frame)?);
        }
        let result = if op == TextOp::Byte {
            let byte = self.call(self.text.byte, &values, frame)[0];
            vec![frame.builder.ins().ireduce(types::I8, byte)]
        } else {
            self.call(self.text.part, &values, frame)
        };
        frame.waiting.truncate(waiting);
        self.done_with(text.ty, &held, owned, frame);
        Ok(result)
    }

    /// A call of a file function.
    pub(super) fn file_call(
        &mut self,
        op: FileOp,
        args: &[Expr],
        ty: Type,
        frame: &mut Frame,
    ) -> Result<Vec<Value>, Error> {
        let (operands, pointers) = self.texts_of(args, frame)?;
        let at = FileOp::ALL
            .iter()
            .position(|known| *known == op)
            .ok_or_else(refused)?;
        let function = self.text.files[at];
        let result = if op.gives() == Gives::Bool {
            let answer = self.call(function, &pointers, frame)[0];
            vec![Self::yes_no(answer, frame)]
        } else {
            self.written(function, &pointers, ty, frame)
        };
        self.done_with_all(args, operands, frame);
        Ok(result)
    }

    /// Whether 2 texts hold a sign of a comparison, as a flag of the
    /// machine. A sign like `<` asks for the order of their bytes.
    pub(super) fn texts_hold(
        &mut self,
        op: Comparison,
        left: Value,
        right: Value,
        frame: &mut Frame,
    ) -> Value {
        if op.equality() {
            return self.same_texts(left, right, op == Comparison::NotEqual, frame);
        }
        let order = self.call(self.text.order, &[left, right], frame)[0];
        frame.builder.ins().icmp_imm_s(int_code(op, true), order, 0)
    }

    /// `==` or `!=` of a text and a text in quotes, as a flag of the
    /// machine. The text in quotes is compared from the data of the
    /// program, with no text made for it.
    pub(super) fn text_is(
        &mut self,
        value: &Expr,
        letters: &str,
        differ: bool,
        frame: &mut Frame,
    ) -> Result<Value, Error> {
        let (held, owned) = self.operand(value, frame)?;
        let length = i64::try_from(letters.len()).map_err(|_| refused())?;
        let bytes = if letters.is_empty() {
            frame.builder.ins().iconst(types::I64, 0)
        } else {
            self.data_address(letters, frame)?
        };
        let length = frame.builder.ins().iconst(types::I64, length);
        let same = self.call(self.text.is, &[held[0], bytes, length], frame)[0];
        self.done_with(value.ty, &held, owned, frame);
        Ok(Self::answer(same, differ, frame))
    }

    /// Whether 2 texts are the same, or with `differ` whether they are not,
    /// as a flag of the machine.
    fn same_texts(&mut self, left: Value, right: Value, differ: bool, frame: &mut Frame) -> Value {
        let same = self.call(self.text.same, &[left, right], frame)[0];
        Self::answer(same, differ, frame)
    }

    /// A flag of the machine from a runtime answer of 1 or 0: whether it
    /// is 1, or with `differ` whether it is 0.
    fn answer(same: Value, differ: bool, frame: &mut Frame) -> Value {
        let code = if differ {
            IntCC::NotEqual
        } else {
            IntCC::Equal
        };
        frame.builder.ins().icmp_imm_s(code, same, 1)
    }
}
