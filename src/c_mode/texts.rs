//! Texts, the file and system functions, time, random numbers, `expect`
//! and the `!` behind a value. A text is the address of a text of the
//! runtime, which only its value owns.

use super::{
    Writer,
    emit::{CExpr, Frame, Held},
    numbers::letters_of,
    places::{Spot, c_string},
    value::{refused, wrapped},
};
use crate::{
    ast::Comparison,
    builtins::{FileOp, Gives, SystemOp, TimeOp},
    error::Error,
    typed::{Expr, ExprKind, Out, Piece, Place, TextOp, Type},
};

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

impl Writer<'_> {
    /// A text in quotes: a new text with its letters.
    pub(super) fn text_value(&mut self, text: &str, f: &mut Frame) -> CExpr {
        f.temp(
            "math_rt_text *",
            "text",
            &format!("math_rt_text_new({}, {})", c_string(text), text.len()),
            true,
        )
    }

    /// Writes a piece of text.
    pub(super) fn write_text(&self, text: &str, f: &mut Frame) {
        if !text.is_empty() {
            f.call(format!("math_rt_write_text({});", c_string(text)));
        }
    }

    /// The values a built in call takes, each with whether it is a copy
    /// of its own.
    fn texts_of(&mut self, args: &[Expr], f: &mut Frame) -> Result<Vec<(String, bool)>, Error> {
        let mut held: Vec<Held> = Vec::with_capacity(args.len());
        let mut owned_all = Vec::with_capacity(args.len());
        let waiting = f.waiting.len();
        for arg in args {
            let (read, owned) = self.operand(arg, f)?;
            if owned {
                self.wait(arg.ty, &read, f);
            }
            owned_all.push(owned);
            held.push(f.hold(read, self.c_type(arg.ty)));
        }
        f.waiting.truncate(waiting);
        let texts = f.settle(held);
        Ok(texts.into_iter().zip(owned_all).collect())
    }

    /// Drops the values a built in call took that were copies of their own.
    fn done_with_all(&mut self, args: &[Expr], operands: &[(String, bool)], f: &mut Frame) {
        for (arg, (value, owned)) in args.iter().zip(operands) {
            self.done_with(arg.ty, value, *owned, f);
        }
    }

    /// The `Option` or `Result` a runtime function writes at an address:
    /// a value of the type `ty`.
    fn written(&mut self, function: &str, values: &[String], ty: Type, f: &mut Frame) -> CExpr {
        let c_type = self.c_type(ty);
        let out = f.slot(&c_type, "written", &self.zero_init(ty));
        let mut all = values.to_vec();
        all.push(format!("(unsigned char *)&{out}"));
        f.call(format!("{function}({});", all.join(", ")));
        CExpr::fixed(out)
    }

    /// A built in method of a text, or `+` of 2 texts. The text is the
    /// first value.
    pub(super) fn text_builtin(
        &mut self,
        op: TextOp,
        args: &[Expr],
        ty: Type,
        f: &mut Frame,
    ) -> Result<CExpr, Error> {
        if matches!(op, TextOp::Byte | TextOp::Part | TextOp::Letter) {
            return self.text_places(op, args, f);
        }
        let operands = self.texts_of(args, f)?;
        let values: Vec<String> = operands.iter().map(|(value, _)| value.clone()).collect();
        let joined = values.join(", ");
        let (function, base) = match op {
            TextOp::Count => ("math_rt_text_count", "count"),
            TextOp::Empty => ("math_rt_text_empty", "empty"),
            TextOp::Number => ("math_rt_text_number", "number"),
            TextOp::Lines => ("math_rt_text_lines", "lines"),
            TextOp::Words => ("math_rt_text_words", "words"),
            TextOp::Trim => ("math_rt_text_trim", "trimmed"),
            TextOp::Split => ("math_rt_text_split", "parts"),
            TextOp::Contains => ("math_rt_text_contains", "has"),
            TextOp::StartsWith => ("math_rt_text_starts_with", "starts"),
            TextOp::EndsWith => ("math_rt_text_ends_with", "ends"),
            TextOp::Join => ("math_rt_text_join", "joined"),
            TextOp::Size => ("math_rt_text_size", "size"),
            TextOp::Byte | TextOp::Part | TextOp::Letter | TextOp::Append => return Err(refused()),
        };
        let result = match op {
            TextOp::Count | TextOp::Size => {
                f.temp("int64_t", base, &format!("{function}({joined})"), false)
            }
            TextOp::Lines | TextOp::Words | TextOp::Split => f.temp(
                "math_rt_list *",
                base,
                &format!("{function}({joined})"),
                true,
            ),
            TextOp::Trim | TextOp::Join => f.temp(
                "math_rt_text *",
                base,
                &format!("{function}({joined})"),
                true,
            ),
            TextOp::Empty | TextOp::Contains | TextOp::StartsWith | TextOp::EndsWith => f.temp(
                "uint8_t",
                base,
                &format!("(uint8_t){function}({joined})"),
                false,
            ),
            _ => self.written(function, &values, ty, f),
        };
        self.done_with_all(args, &operands, f);
        Ok(result)
    }

    /// `+=` of a text: the runtime takes the text of the place over and
    /// gives the text the place holds from then on. A text in quotes adds
    /// its bytes with no text made for it.
    pub(super) fn text_append(
        &mut self,
        args: &[Expr],
        place: &Place,
        f: &mut Frame,
    ) -> Result<CExpr, Error> {
        let [piece] = args else {
            return Err(refused());
        };
        if let Some(letters) = letters_of(piece) {
            let bytes = if letters.is_empty() {
                "NULL".to_string()
            } else {
                c_string(letters)
            };
            let spot = self.reach(place, false, f)?;
            let line = format!(
                "{0} = math_rt_text_append_bytes({0}, {bytes}, {1});",
                spot.text(),
                letters.len()
            );
            self.grown(&spot, line, f);
            return Ok(CExpr::none());
        }
        let (held, owned) = self.operand(piece, f)?;
        let held = self.named(held, piece.ty, "piece", f);
        let waiting = f.waiting.len();
        if owned {
            self.wait(piece.ty, &held, f);
        }
        let spot = self.reach(place, false, f)?;
        let line = format!(
            "{0} = math_rt_text_append({0}, {1});",
            spot.text(),
            held.text
        );
        self.grown(&spot, line, f);
        f.waiting.truncate(waiting);
        self.done_with(piece.ty, &held.text, owned, f);
        Ok(CExpr::none())
    }

    fn grown(&self, spot: &Spot, line: String, f: &mut Frame) {
        match spot.local() {
            Some(local) => f.assign(local, line),
            None => f.call(line),
        }
    }

    /// `byte(at)` and `part(from, to)` of a text, and `letter(code)`. Each
    /// number goes to the runtime as a whole number, which it checks.
    fn text_places(&mut self, op: TextOp, args: &[Expr], f: &mut Frame) -> Result<CExpr, Error> {
        if op == TextOp::Letter {
            let [code] = args else {
                return Err(refused());
            };
            let code = self.index(code, f)?;
            return Ok(f.temp(
                "math_rt_text *",
                "letter",
                &format!("math_rt_text_letter({code})"),
                true,
            ));
        }
        let [text, places @ ..] = args else {
            return Err(refused());
        };
        let (held, owned) = self.operand(text, f)?;
        let held = self.named(held, text.ty, "text", f);
        let waiting = f.waiting.len();
        if owned {
            self.wait(text.ty, &held, f);
        }
        let text_held = f.hold(held.clone(), self.c_type(text.ty));
        let mut values = Vec::new();
        for place in places {
            let at = self.index(place, f)?;
            values.push(f.temp("int64_t", "at", &at, false).text);
        }
        values.insert(0, f.settle_one(text_held));
        let result = if op == TextOp::Byte {
            f.temp(
                "uint8_t",
                "byte",
                &format!("(uint8_t)math_rt_text_byte({})", values.join(", ")),
                false,
            )
        } else {
            f.temp(
                "math_rt_text *",
                "part",
                &format!("math_rt_text_part({})", values.join(", ")),
                true,
            )
        };
        f.waiting.truncate(waiting);
        self.done_with(text.ty, &held.text, owned, f);
        Ok(result)
    }

    /// A call of a file function.
    pub(super) fn file_call(
        &mut self,
        op: FileOp,
        args: &[Expr],
        ty: Type,
        f: &mut Frame,
    ) -> Result<CExpr, Error> {
        let operands = self.texts_of(args, f)?;
        let values: Vec<String> = operands.iter().map(|(value, _)| value.clone()).collect();
        let function = file_symbol(op);
        let result = if op.gives() == Gives::Bool {
            f.temp(
                "uint8_t",
                "exists",
                &format!("(uint8_t){function}({})", values.join(", ")),
                true,
            )
        } else {
            self.written(function, &values, ty, f)
        };
        self.done_with_all(args, &operands, f);
        Ok(result)
    }

    /// Whether 2 texts hold a sign of a comparison, as a condition of C. A
    /// sign like `<` asks for the order of their bytes.
    pub(super) fn texts_hold(
        &mut self,
        op: Comparison,
        left: &str,
        right: &str,
        f: &mut Frame,
    ) -> String {
        if op.equality() {
            let same = f
                .temp(
                    "int64_t",
                    "same",
                    &format!("math_rt_text_same({left}, {right})"),
                    false,
                )
                .text;
            let sign = if op == Comparison::NotEqual {
                "!="
            } else {
                "=="
            };
            return format!("{same} {sign} 1");
        }
        let order = f
            .temp(
                "int64_t",
                "order",
                &format!("math_rt_text_order({left}, {right})"),
                false,
            )
            .text;
        format!("{order} {} 0", op.sign())
    }

    /// `==` or `!=` of a text and a text in quotes, as a condition of C.
    /// The text in quotes is compared from its letters, with no text made
    /// for it.
    pub(super) fn text_is(
        &mut self,
        value: &Expr,
        letters: &str,
        differ: bool,
        f: &mut Frame,
    ) -> Result<CExpr, Error> {
        let (held, owned) = self.operand(value, f)?;
        let held = self.named(held, value.ty, "text", f);
        let bytes = if letters.is_empty() {
            "NULL".to_string()
        } else {
            c_string(letters)
        };
        let same = f
            .temp(
                "int64_t",
                "same",
                &format!("math_rt_text_is({}, {bytes}, {})", held.text, letters.len()),
                false,
            )
            .text;
        self.done_with(value.ty, &held.text, owned, f);
        let sign = if differ { "!=" } else { "==" };
        Ok(CExpr::fixed(format!("{same} {sign} 1")))
    }

    /// A text with values in braces. Each value is computed first, and then
    /// the pieces are written into the new text.
    pub(super) fn format(&mut self, pieces: &[Piece], f: &mut Frame) -> Result<CExpr, Error> {
        let mut held = Vec::new();
        let mut kinds = Vec::new();
        let waiting = f.waiting.len();
        for piece in pieces {
            if let Piece::Value(expr) = piece {
                let (read, owned) = self.operand(expr, f)?;
                if owned {
                    self.wait(expr.ty, &read, f);
                }
                kinds.push((expr.ty, owned));
                held.push(f.hold(read, self.c_type(expr.ty)));
            }
        }
        f.waiting.truncate(waiting);
        let values = f.settle(held);
        f.call("math_rt_begin();");
        let mut computed = values.iter().zip(&kinds);
        for piece in pieces {
            match piece {
                Piece::Letters(letters) => self.write_text(letters, f),
                Piece::Value(_) => {
                    if let Some((value, (ty, _))) = computed.next() {
                        self.write_alone(*ty, value, f);
                    }
                }
            }
        }
        let made = f.temp("math_rt_text *", "made", "math_rt_end()", true);
        for (value, (ty, owned)) in values.iter().zip(&kinds) {
            self.done_with(*ty, value, *owned, f);
        }
        Ok(made)
    }

    /// A function of the system. The runtime gives the address of a new
    /// text or list, or NULL for a `None`.
    pub(super) fn system_call(
        &mut self,
        op: SystemOp,
        args: &[Expr],
        ty: Type,
        f: &mut Frame,
    ) -> Result<CExpr, Error> {
        let c_type = self.c_type(ty);
        Ok(match op {
            SystemOp::Env => {
                let [name] = args else {
                    return Err(refused());
                };
                let (read, owned) = self.operand(name, f)?;
                let read = self.fixed(read, name.ty, "name", f);
                let made = f.temp(
                    &c_type,
                    "value",
                    &format!("math_rt_env({})", read.text),
                    true,
                );
                self.done_with(name.ty, &read.text, owned, f);
                made
            }
            SystemOp::ReadLine => f.temp(&c_type, "line", "math_rt_read_line()", true),
            SystemOp::ReadInput => f.temp(&c_type, "input", "math_rt_read_input()", true),
            SystemOp::Args => f.temp(&c_type, "args", "math_rt_args()", true),
            SystemOp::Exit => {
                let [code] = args else {
                    return Err(refused());
                };
                let number = self.value(code, f)?;
                f.call(format!("math_rt_exit((int64_t){});", number.text));
                CExpr::none()
            }
        })
    }

    /// `clock`, `sleep`, `now` and `time`, which read the clocks of the
    /// system.
    pub(super) fn time_call(
        &mut self,
        op: TimeOp,
        args: &[Expr],
        ty: Type,
        f: &mut Frame,
    ) -> Result<CExpr, Error> {
        Ok(match op {
            TimeOp::Clock => f.temp("double", "clock", "math_rt_clock()", true),
            TimeOp::Sleep => {
                let [seconds] = args else {
                    return Err(refused());
                };
                let seconds = self.value(seconds, f)?;
                f.call(format!("math_rt_sleep({});", seconds.text));
                CExpr::none()
            }
            TimeOp::Now => {
                let stamp = f.temp("int64_t", "stamp", "math_rt_now()", true).text;
                self.time_at(&stamp, ty, f)
            }
            TimeOp::Local => {
                let mut held = Vec::with_capacity(args.len());
                for arg in args {
                    let value = self.value(arg, f)?;
                    held.push(f.hold(value, self.c_type(arg.ty)));
                }
                let parts = f.settle(held);
                let stamp = f
                    .temp(
                        "int64_t",
                        "stamp",
                        &format!("math_rt_local({})", parts.join(", ")),
                        true,
                    )
                    .text;
                self.time_at(&stamp, ty, f)
            }
        })
    }

    /// The `Time` at the milliseconds `stamp`: the stamp, then the zone of
    /// this place at that moment.
    fn time_at(&mut self, stamp: &str, ty: Type, f: &mut Frame) -> CExpr {
        let zone = f
            .temp("int64_t", "zone", &format!("math_rt_zone({stamp})"), true)
            .text;
        CExpr::fixed(self.of_fields(ty, &[stamp.to_string(), zone]))
    }

    /// `random`, or with a value `seed` of that value.
    pub(super) fn chance(&mut self, args: &[Expr], f: &mut Frame) -> Result<CExpr, Error> {
        let Some(start) = args.first() else {
            return Ok(f.temp("double", "random", "math_rt_random()", true));
        };
        let start = self.value(start, f)?;
        f.call(format!("math_rt_seed((uint64_t){});", start.text));
        Ok(CExpr::none())
    }

    /// The writes go to the stream `out` from here on.
    pub(super) fn begin_out(&self, out: Out, f: &mut Frame) {
        if out == Out::Stderr {
            f.call("math_rt_error_begin();");
        }
    }

    /// The writes go back to where they went before `begin_out`.
    pub(super) fn end_out(&self, out: Out, f: &mut Frame) {
        if out == Out::Stderr {
            f.call("math_rt_error_end();");
        }
    }

    /// `expect`: when the condition does not hold, the message goes to
    /// stderr and the program ends. A comparison writes the values it
    /// computed behind the message.
    pub(super) fn expect(
        &mut self,
        condition: &Expr,
        message: &str,
        f: &mut Frame,
    ) -> Result<(), Error> {
        if let ExprKind::Compare { first, links } = &condition.kind {
            return self.expect_chain(first, links, message, f);
        }
        let holds = self.truth(condition, f)?;
        self.fail_unless(&holds.text, message, &[], false, f);
        Ok(())
    }

    /// `expect` of a comparison, like `a < b` or `0 <= x < 1`. Each value is
    /// computed once and kept for the message. The chain stops at the first
    /// pair that does not hold, so a value behind it is never computed.
    fn expect_chain(
        &mut self,
        first: &Expr,
        links: &[(Comparison, Expr)],
        message: &str,
        f: &mut Frame,
    ) -> Result<(), Error> {
        let chain = links.len() > 1;
        let waiting = f.waiting.len();
        let left = self.value(first, f)?;
        let left = self.fixed(left, first.ty, "left", f);
        self.wait(first.ty, &left, f);
        let mut values = vec![(first.ty, left.text)];
        for (op, right) in links {
            let computed = self.value(right, f)?;
            let computed = self.fixed(computed, right.ty, "right", f);
            self.wait(right.ty, &computed, f);
            values.push((right.ty, computed.text));
            let [.., (left_type, left), (right_type, right)] = values.as_slice() else {
                return Err(refused());
            };
            let holds = if left_type.is_number() {
                self.number_holds(*op, (left, *left_type), (right, *right_type))
            } else if *left_type == Type::Text {
                let (left, right) = (left.clone(), right.clone());
                self.texts_hold(*op, &left, &right, f)
            } else {
                format!("{left} {} {right}", op.sign())
            };
            let values_now = values.clone();
            self.fail_unless(&holds, message, &values_now, chain, f);
        }
        f.waiting.truncate(waiting);
        for (ty, value) in &values {
            self.release(*ty, value, f);
        }
        Ok(())
    }

    /// Ends the program when the condition does not hold, with the message
    /// of an `expect` on stderr. A comparison of 2 values writes them as
    /// left and right, a `chain` writes every value it computed.
    fn fail_unless(
        &mut self,
        holds: &str,
        message: &str,
        values: &[(Type, String)],
        chain: bool,
        f: &mut Frame,
    ) {
        f.open();
        f.call("math_rt_error_begin();");
        self.write_text(message, f);
        let count = values.len();
        for (at, (ty, value)) in values.iter().enumerate() {
            let before = match (chain, at) {
                (false, 0) => ", left is ",
                (false, _) => ", right is ",
                (true, 0) => ", the values are ",
                (true, _) if at + 1 == count => " and ",
                (true, _) => ", ",
            };
            self.write_text(before, f);
            self.write_inside(*ty, value, f);
        }
        self.write_text("\n", f);
        f.call("math_rt_expect_failed();");
        let fail = f.close();
        f.nest(vec![(format!("if (!{})", wrapped(holds)), fail)]);
    }

    /// The `!` behind a value: what its `Some` or its `Ok` holds, a value
    /// of the type `ty`. Any other case writes `message` and the value to
    /// stderr and ends the program.
    pub(super) fn unwrap(
        &mut self,
        value: &Expr,
        option: bool,
        message: &str,
        ty: Type,
        f: &mut Frame,
    ) -> Result<CExpr, Error> {
        // A local or a field of it is read in place, and its part is a copy.
        // Any other value is a copy of its own, whose first case holds only
        // its part, so the part takes over what the whole holds.
        if let Some(whole) = self.borrowed(value, f)? {
            let part = self.unwrapped_part(value, &whole, option, message, ty, f);
            return Ok(self.cloned(ty, part, f));
        }
        let whole = self.value(value, f)?;
        let whole = self.fixed(whole, value.ty, "whole", f);
        Ok(self.unwrapped_part(value, &whole, option, message, ty, f))
    }

    /// What the `Some` or the `Ok` of the value `whole` holds. Any other
    /// case writes `message` and the value to stderr and ends the program.
    pub(super) fn unwrapped_part(
        &mut self,
        value: &Expr,
        whole: &CExpr,
        option: bool,
        message: &str,
        ty: Type,
        f: &mut Frame,
    ) -> CExpr {
        let fine = self.is_case(value.ty, &whole.text, 0);
        f.open();
        f.call("math_rt_error_begin();");
        self.write_text(message, f);
        if option {
            self.write_text("`None`", f);
        } else {
            self.write_inside(value.ty, &whole.text, f);
        }
        self.write_text("\n", f);
        f.call("math_rt_expect_failed();");
        let fail = f.close();
        f.nest(vec![(format!("if (!({fine}))"), fail)]);
        if ty == Type::Unit {
            return CExpr::none();
        }
        let path = self.case_value(value.ty, 0, 0);
        whole.with(format!("{}{path}", whole.text))
    }
}
