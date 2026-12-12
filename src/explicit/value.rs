//! The values of explicit code. The syntax tree keeps no brackets, so a
//! value gets the `( )` the order of the signs needs, the same order the
//! parser reads them in.

use super::{
    Printer,
    doc::{CALL, Doc, STRUCT, WIDTH, text},
    type_text,
};
use crate::{
    ast::{
        Arm, BinaryOp, Expr, ExprKind, Lambda, Logic, PARAM, Piece, SECOND, Statement, TypeName,
        VOID,
    },
    check::{Wrap, Written},
    error::Pos,
    lexer::TokenKind,
    number::named,
};

/// How tightly a value binds, from loose to tight: `or` and `xor`, `and`,
/// `not`, a comparison, a sum, a product or a shift, a minus in front, a
/// power, and a value that binds most, like a name or a call.
const OR: u8 = 1;
const AND: u8 = 2;
const NOT: u8 = 3;
const COMPARE: u8 = 4;
const SUM: u8 = 5;
const PRODUCT: u8 = 6;
const UNARY: u8 = 7;
const POWER: u8 = 8;
pub(super) const ATOM: u8 = 9;

/// Values between brackets, which go 1 to a line when they do not fit.
/// `separator` stands between 2 of them, a `,` or nothing.
pub(super) fn list(open: &str, items: Vec<Doc>, close: &str, separator: &str) -> Doc {
    list_in(open, items, close, separator, Some(CALL))
}

fn list_in(open: &str, items: Vec<Doc>, close: &str, separator: &str, limit: Option<usize>) -> Doc {
    if items.is_empty() {
        return text(format!("{open}{close}"));
    }
    let mut inside = vec![Doc::Soft];
    let count = items.len();
    for (at, item) in items.into_iter().enumerate() {
        inside.push(item);
        if at + 1 < count {
            inside.push(text(separator));
            inside.push(Doc::Line);
        }
    }
    Doc::Group(
        limit,
        vec![text(open), Doc::Nest(inside), Doc::Soft, text(close)],
    )
}

impl Printer<'_> {
    /// A value that binds at least as tightly as `level`, in `( )` when it
    /// binds looser.
    pub(super) fn value(&mut self, value: &Expr, level: u8) -> Doc {
        if let Some(name) = self.hoisted(value) {
            return name;
        }
        let (doc, binds) = self.bare_value(value);
        if self.facts().copies.contains(&value.pos) {
            return Doc::Group(None, vec![doc, text(".copy()")]);
        }
        // A value that became another type to fit its place is wrapped in
        // what made it so.
        if let Some((wrap, Written::Is(ty))) = self.facts().wraps.get(&value.pos) {
            let head = match wrap {
                Wrap::Number => format!("{ty}("),
                Wrap::Some => format!("{}.Some(", prefix(ty)),
                Wrap::Weak => "Weak.new(".to_string(),
            };
            return Doc::Group(None, vec![text(head), doc, text(")")]);
        }
        if binds < level {
            return Doc::Group(None, vec![text("("), doc, text(")")]);
        }
        doc
    }

    fn bare_value(&mut self, value: &Expr) -> (Doc, u8) {
        let pos = value.pos;
        if let Some(made) = self.in_place(value) {
            return (made, ATOM);
        }
        match &value.kind {
            ExprKind::Number(_) | ExprKind::Whole(_) | ExprKind::Imaginary(_) => {
                (self.number(pos), ATOM)
            }
            ExprKind::Byte(_) | ExprKind::Text(_) => {
                (text(self.token_text(pos).unwrap_or_default()), ATOM)
            }
            ExprKind::Format(pieces) => (self.format(pos, pieces), ATOM),
            ExprKind::Bool(truth) => (text(truth.to_string()), ATOM),
            ExprKind::Variable(name) => (self.name(name, pos), ATOM),
            ExprKind::SelfValue => (text("self"), ATOM),
            ExprKind::Negate(inner) => {
                if let Some(number) = self.negative_number(value) {
                    return (number, UNARY);
                }
                (
                    Doc::Group(None, vec![text("-"), self.value(inner, UNARY)]),
                    UNARY,
                )
            }
            ExprKind::Binary { op, left, right } => self.binary(*op, left, right),
            ExprKind::Not(inner) => (
                Doc::Group(None, vec![text("not "), self.value(inner, NOT)]),
                NOT,
            ),
            ExprKind::Logic { op, left, right } => {
                let level = match op {
                    Logic::And => AND,
                    Logic::Or | Logic::Xor => OR,
                };
                let left = self.value(left, level);
                let right = self.value(right, level + 1);
                (
                    Doc::Group(None, vec![left, text(format!(" {} ", op.word())), right]),
                    level,
                )
            }
            ExprKind::Shift { up, value, by } => {
                let word = if *up { " shl " } else { " shr " };
                let value = self.value(value, PRODUCT);
                let by = self.value(by, UNARY);
                (Doc::Group(None, vec![value, text(word), by]), PRODUCT)
            }
            ExprKind::Compare { first, links } => {
                let mut docs = vec![self.value(first, SUM)];
                for link in links {
                    docs.push(text(format!(" {} ", link.op.sign())));
                    docs.push(self.value(&link.right, SUM));
                }
                (Doc::Group(None, docs), COMPARE)
            }
            ExprKind::Call { name, args, types } => {
                let mut head = if self.facts().of_self.contains(&pos) {
                    format!("self.{name}")
                } else {
                    name.clone()
                };
                head.push_str(&self.call_types(types, pos));
                let args = args.iter().map(|arg| self.value(arg, 0)).collect();
                (
                    Doc::Group(None, vec![text(head), list("(", args, ")", ",")]),
                    ATOM,
                )
            }
            ExprKind::Expect { condition, .. } => {
                let condition = self.value(condition, 0);
                (
                    Doc::Group(None, vec![text("expect("), condition, text(")")]),
                    ATOM,
                )
            }
            ExprKind::Array(elements) => {
                let elements = elements
                    .iter()
                    .map(|element| self.value(element, 0))
                    .collect();
                (list_in("[", elements, "]", "", None), ATOM)
            }
            ExprKind::Dict(entries) => {
                if entries.is_empty() {
                    return (text("[:]"), ATOM);
                }
                let entries = entries
                    .iter()
                    .map(|(key, value)| {
                        Doc::Group(
                            None,
                            vec![self.value(key, 0), text(": "), self.value(value, 0)],
                        )
                    })
                    .collect();
                (list_in("[", entries, "]", "", None), ATOM)
            }
            ExprKind::Index { base, index } => {
                let base = self.value(base, ATOM);
                let index = self.value(index, 0);
                (
                    Doc::Group(None, vec![base, text("["), index, text("]")]),
                    ATOM,
                )
            }
            ExprKind::Field { base, name } => {
                let base = self.value(base, ATOM);
                let call = if self.facts().bare_calls.contains(&pos) {
                    let types = self
                        .facts()
                        .types
                        .get(&pos)
                        .map(|types| written_types(types));
                    format!("{}()", types.unwrap_or_default())
                } else {
                    String::new()
                };
                (
                    Doc::Group(None, vec![base, text(format!(".{name}{call}"))]),
                    ATOM,
                )
            }
            ExprKind::MethodCall {
                base,
                name,
                args,
                types,
            } => {
                let base = self.value(base, ATOM);
                let head = format!(".{name}{}", self.call_types(types, pos));
                let args = args.iter().map(|arg| self.value(arg, 0)).collect();
                (
                    Doc::Group(None, vec![base, text(head), list("(", args, ")", ",")]),
                    ATOM,
                )
            }
            ExprKind::Literal {
                library,
                name,
                types,
                fields,
            } => {
                let mut head = match library {
                    Some(library) => format!("{library}.{name}"),
                    None => name.clone(),
                };
                if !types.is_empty() {
                    let types: Vec<String> = types.iter().map(type_text).collect();
                    head.push_str(&format!("<{}>", types.join(", ")));
                } else if let Some(Written::Is(ty)) = self.facts().prefixes.get(&pos) {
                    head = prefix(ty);
                }
                let fields = fields
                    .iter()
                    .map(|field| {
                        Doc::Group(
                            None,
                            vec![
                                text(format!("{}: ", field.name)),
                                self.value(&field.value, 0),
                            ],
                        )
                    })
                    .collect();
                let body = list_in("{ ", fields, " }", "", Some(STRUCT.max(1)));
                (Doc::Group(None, vec![text(format!("{head} ")), body]), ATOM)
            }
            ExprKind::Lambda(lambda) => (self.lambda(lambda), ATOM),
            ExprKind::Fresh { name, ty } => {
                let written = match ty {
                    Some(ty) => format!("let {name}: {}", type_text(ty)),
                    None => match self.name_type(pos) {
                        Some(ty) => format!("let {name}: {ty}"),
                        None => format!("let {name}"),
                    },
                };
                (text(written), ATOM)
            }
            ExprKind::If {
                condition,
                then,
                otherwise,
            } => {
                let mut docs = vec![
                    text("if "),
                    self.value(condition, 0),
                    text(" "),
                    self.block(then, false),
                ];
                if let Some(otherwise) = otherwise {
                    docs.push(text(" else "));
                    // An `else if` is an `else` whose block holds only that
                    // `if`.
                    match (&otherwise.tail, otherwise.statements.is_empty()) {
                        (Some(inner), true)
                            if matches!(inner.kind, ExprKind::If { .. })
                                && inner.pos.line == otherwise.end.line =>
                        {
                            docs.push(self.value(inner, 0));
                        }
                        _ => docs.push(self.block(otherwise, false)),
                    }
                } else if let Some(dropped) = self.facts().elses.get(&pos) {
                    // The values that moved in the block of the `if` drop
                    // in an `else` the source does not write.
                    let inside = self.drop_lines(dropped);
                    docs.push(text(" else "));
                    docs.push(Doc::Group(
                        Some(0),
                        vec![text("{"), Doc::Nest(inside), Doc::Hard, text("}")],
                    ));
                }
                (Doc::Group(None, docs), ATOM)
            }
            ExprKind::Case { ty, name, args } => {
                (self.case(ty.as_ref(), name, args.as_deref(), pos), ATOM)
            }
            ExprKind::Try(inner) => match self.facts().tries.get(&pos) {
                Some((option, gives)) => (self.try_out(inner, *option, gives, pos), ATOM),
                None => (
                    Doc::Group(None, vec![self.value(inner, ATOM), text("?")]),
                    ATOM,
                ),
            },
            ExprKind::Unwrap(inner) => (
                Doc::Group(None, vec![self.value(inner, ATOM), text("!")]),
                ATOM,
            ),
            ExprKind::Match { value, arms, .. } => {
                let value = self.value(value, ATOM);
                let mut inside = Vec::new();
                for arm in arms {
                    inside.push(Doc::Hard);
                    inside.extend(self.comments_before(arm.pos.line));
                    inside.push(self.arm(arm));
                }
                (
                    Doc::Group(
                        Some(0),
                        vec![value, text(" {"), Doc::Nest(inside), Doc::Hard, text("}")],
                    ),
                    ATOM,
                )
            }
        }
    }

    /// A `?` at `pos` that drops locals on its way out, written out as a
    /// match. The first case gives what it holds, the other one runs the
    /// drops and leaves the function with that case. `gives` is the type
    /// of what the first case holds.
    fn try_out(&mut self, inner: &Expr, option: bool, gives: &Written, pos: Pos) -> Doc {
        let value = self.value(inner, ATOM);
        let found = self.free_name("found");
        let first = if option { "Some" } else { "Ok" };
        let first = match gives {
            Written::Is(ty) if ty == VOID => format!("{first} {{}}"),
            Written::Is(ty) => format!("{first}({found}: {ty}) {found}"),
            Written::Varies => format!("{first}({found}) {found}"),
        };
        let owner = prefix(self.gives.as_deref().unwrap_or_default());
        let (head, back) = if option {
            ("None".to_string(), format!("return {owner}.None"))
        } else {
            let why = self.free_name("why");
            (
                format!("Err({why}: Text)"),
                format!("return {owner}.Err({why})"),
            )
        };
        let mut leave = self.drops_at(pos);
        leave.push(Doc::Hard);
        leave.push(text(back));
        let other = Doc::Group(
            Some(0),
            vec![
                text(format!("{head} {{")),
                Doc::Nest(leave),
                Doc::Hard,
                text("}"),
            ],
        );
        let arms = vec![Doc::Hard, text(first), Doc::Hard, other];
        Doc::Group(
            Some(0),
            vec![value, text(" {"), Doc::Nest(arms), Doc::Hard, text("}")],
        )
    }

    fn binary(&mut self, op: BinaryOp, left: &Expr, right: &Expr) -> (Doc, u8) {
        let (level, left_level, right_level) = match op {
            BinaryOp::Add | BinaryOp::Subtract => (SUM, SUM, PRODUCT),
            BinaryOp::Multiply | BinaryOp::Divide | BinaryOp::Remainder => {
                (PRODUCT, PRODUCT, UNARY)
            }
            BinaryOp::Power => (POWER, ATOM, UNARY),
        };
        let left = self.value(left, left_level);
        let right = self.value(right, right_level);
        if op == BinaryOp::Power {
            return (Doc::Group(None, vec![left, text("^"), right]), level);
        }
        (
            Doc::Group(None, vec![left, text(format!(" {} ", op.sign())), right]),
            level,
        )
    }

    /// A bare name: a field or a method of `self` gets `self.`, a call gets
    /// `()`, and a case gets its enum in front.
    fn name(&self, name: &str, pos: Pos) -> Doc {
        let facts = self.facts();
        if let Some(Written::Is(ty)) = facts.prefixes.get(&pos) {
            return text(format!("{}.{name}", prefix(ty)));
        }
        let mut written = String::new();
        if facts.of_self.contains(&pos) {
            written.push_str("self.");
        }
        written.push_str(name);
        if facts.bare_calls.contains(&pos) {
            if let Some(types) = facts.types.get(&pos) {
                written.push_str(&written_types(types));
            }
            written.push_str("()");
        }
        text(written)
    }

    /// A case as a value, with its enum in front.
    fn case(&mut self, ty: Option<&TypeName>, name: &str, args: Option<&[Expr]>, pos: Pos) -> Doc {
        let owner = match (self.facts().prefixes.get(&pos), ty) {
            (Some(Written::Is(found)), _) => Some(prefix(found)),
            (_, Some(ty)) => Some(prefix(&type_text(ty))),
            (_, None) => None,
        };
        let head = match owner {
            Some(owner) => format!("{owner}.{name}"),
            None => name.to_string(),
        };
        match args {
            // A written number in a conversion is the number of that type.
            // A type name of a template converts too, like `T(2)`.
            Some([only]) if ty.is_none() && self.number_at(only) && self.converts(name, only) => {
                let number = self.token_text(only.pos).unwrap_or_default();
                text(format!("{name}({number})"))
            }
            Some(args) => {
                let args = args.iter().map(|arg| self.value(arg, 0)).collect();
                Doc::Group(
                    None,
                    vec![text(head), list_in("(", args, ")", "", Some(CALL))],
                )
            }
            None => text(head),
        }
    }

    /// The value is a written number with no sign in front.
    fn number_at(&self, value: &Expr) -> bool {
        matches!(value.kind, ExprKind::Number(_) | ExprKind::Whole(_))
    }

    /// `name(number)` makes the number of a type: a number type, or a type
    /// name of a template that the number has as its type.
    fn converts(&self, name: &str, number: &Expr) -> bool {
        named(name).is_some()
            || matches!(self.facts().numbers.get(&number.pos), Some(Written::Is(ty)) if ty == name)
    }

    fn arm(&mut self, arm: &Arm) -> Doc {
        let mut head = arm.case.clone().unwrap_or_else(|| "_".to_string());
        if !arm.binds.is_empty() {
            let binds: Vec<String> = arm
                .binds
                .iter()
                .map(|bind| match &bind.name {
                    None => "_".to_string(),
                    Some(name) => match bind
                        .ty
                        .as_ref()
                        .map(type_text)
                        .or_else(|| self.name_type(bind.pos))
                    {
                        Some(ty) => format!("{name}: {ty}"),
                        None => name.clone(),
                    },
                })
                .collect();
            head.push_str(&format!("({})", binds.join(" ")));
        }
        let body = match (&arm.body.tail, arm.body.statements.is_empty()) {
            (Some(tail), true)
                if tail.pos.line == arm.pos.line
                    && self.arm_is_value(arm)
                    && !self.facts().drops.contains_key(&arm.body.end) =>
            {
                self.value(tail, 0)
            }
            _ => self.block(&arm.body, false),
        };
        Doc::Group(None, vec![text(format!("{head} ")), body])
    }

    /// The arm has a value and no `{ }` in the source.
    fn arm_is_value(&self, arm: &Arm) -> bool {
        let Some(tail) = &arm.body.tail else {
            return false;
        };
        // The block of an arm in the source starts with a `{` that stands
        // in front of its value.
        let behind = self.tokens_from(arm.pos);
        let open = behind
            .iter()
            .take_while(|token| token.pos.line == arm.pos.line)
            .find(|token| token.pos.column > arm.pos.column && token.kind == TokenKind::LeftBrace);
        open.is_none_or(|open| (open.pos.line, open.pos.column) > (tail.pos.line, tail.pos.column))
    }

    /// A written number, with its type where the type is not its own: an
    /// `R` gets a `.0` and any other type is wrapped in its name. A type
    /// name of a template is a type that is not its own, like `T(2)`.
    fn number(&self, pos: Pos) -> Doc {
        let source = self.token_text(pos).unwrap_or_default().to_string();
        let dotted = source.contains(['.', 'e', 'E']) || source.ends_with('i');
        let ty = match self.facts().numbers.get(&pos) {
            Some(Written::Is(ty)) => ty,
            _ => return text(source),
        };
        match ty.as_str() {
            "Z" if !dotted => text(source),
            "R" if dotted => text(source),
            "R" => text(format!("{source}.0")),
            other => text(format!("{other}({source})")),
        }
    }

    /// A `-` with a written number behind it, which is 1 number.
    fn negative_number(&self, value: &Expr) -> Option<Doc> {
        let ExprKind::Negate(inner) = &value.kind else {
            return None;
        };
        if !matches!(inner.kind, ExprKind::Number(_) | ExprKind::Whole(_)) {
            return None;
        }
        let source = self.token_text(inner.pos)?.to_string();
        let ty = match self
            .facts()
            .numbers
            .get(&value.pos)
            .or_else(|| self.facts().numbers.get(&inner.pos))
        {
            Some(Written::Is(ty)) => ty.clone(),
            _ => return Some(text(format!("-{source}"))),
        };
        let dotted = source.contains(['.', 'e', 'E']);
        Some(match ty.as_str() {
            "Z" if !dotted => text(format!("-{source}")),
            "R" if dotted => text(format!("-{source}")),
            "R" => text(format!("-{source}.0")),
            other => text(format!("{other}(-{source})")),
        })
    }

    /// A text with values in braces, with its letters as the source writes
    /// them.
    fn format(&mut self, pos: Pos, pieces: &[Piece]) -> Doc {
        let letters: Vec<String> = self
            .tokens_from(pos)
            .iter()
            .scan(0_usize, |depth, token| {
                if *depth == usize::MAX {
                    return None;
                }
                Some(match &token.kind {
                    TokenKind::TextStart(_) => {
                        *depth += 1;
                        (*depth == 1).then_some(token)
                    }
                    TokenKind::TextMiddle(_) => (*depth == 1).then_some(token),
                    TokenKind::TextEnd(_) => {
                        let last = *depth == 1;
                        *depth -= 1;
                        if *depth == 0 {
                            *depth = usize::MAX;
                        }
                        last.then_some(token)
                    }
                    _ => None,
                })
            })
            .flatten()
            .map(|token| self.source[token.range.clone()].to_string())
            .collect();
        let mut docs = Vec::new();
        let mut letters = letters.into_iter();
        for piece in pieces {
            match piece {
                Piece::Letters(_) => docs.push(text(letters.next().unwrap_or_default())),
                Piece::Value(value) => docs.push(self.value(value, 0)),
            }
        }
        Doc::Group(Some(usize::MAX), docs)
    }

    /// A function written in place, with the head the checker found: the
    /// names `a` and `b`, their types, what it gives and what it copies.
    fn in_place(&mut self, value: &Expr) -> Option<Doc> {
        if self.opened.contains(&value.pos) {
            return None;
        }
        let (takes, gives, copies) = self.facts().lambdas.get(&value.pos)?.clone();
        let mut head = "fn".to_string();
        if !copies.is_empty() {
            head.push_str(&format!("[{}]", copies.join(", ")));
        }
        let params: Vec<String> = [PARAM, SECOND]
            .iter()
            .zip(&takes)
            .map(|(name, ty)| match ty {
                Written::Is(ty) => format!("{name}: {ty}"),
                Written::Varies => (*name).to_string(),
            })
            .collect();
        head.push_str(&format!("({})", params.join(", ")));
        if let Written::Is(gives) = gives {
            head.push_str(&format!(" -> {gives}"));
        }
        // The value itself, written with no head of its own.
        self.opened.insert(value.pos);
        let body = self.value(value, 0);
        self.opened.remove(&value.pos);
        Some(Doc::Group(
            Some(WIDTH),
            vec![text(format!("{head} {{ return ")), body, text(" }")],
        ))
    }

    fn lambda(&mut self, lambda: &Lambda) -> Doc {
        let mut head = "fn".to_string();
        if let Some(copies) = &lambda.captures {
            let names: Vec<&str> = copies.iter().map(|named| named.name.as_str()).collect();
            head.push_str(&format!("[{}]", names.join(", ")));
        }
        let params: Vec<String> = lambda
            .params
            .iter()
            .map(|param| {
                format!(
                    "{}{}: {}",
                    if param.mutable { "mut " } else { "" },
                    param.name,
                    type_text(&param.ty)
                )
            })
            .collect();
        head.push_str(&format!("({})", params.join(", ")));
        if let Some(result) = &lambda.result {
            head.push_str(&format!(" -> {}", type_text(result)));
        }
        let gives = lambda
            .result
            .as_ref()
            .is_some_and(|result| type_text(result) != VOID);
        // A body of 1 value stays on the line of its head when it fits.
        let body = &lambda.body;
        let one = match (body.statements.as_slice(), &body.tail) {
            ([], Some(tail)) => Some((tail.as_ref(), gives)),
            (
                [
                    Statement::Return {
                        value: Some(value), ..
                    },
                ],
                None,
            ) => Some((value, true)),
            _ => None,
        };
        if let Some((value, returns)) = one {
            let word = if returns { "return " } else { "" };
            let value = self.value(value, 0);
            return Doc::Group(
                Some(WIDTH),
                vec![text(format!("{head} {{ {word}")), value, text(" }")],
            );
        }
        Doc::Group(
            None,
            vec![text(format!("{head} ")), self.block(body, gives)],
        )
    }

    /// The types written in `< >` at a call, or the ones the checker found
    /// for a call that writes none.
    fn call_types(&self, types: &[Option<TypeName>], pos: Pos) -> String {
        if !types.is_empty() && types.iter().all(Option::is_some) {
            let types: Vec<String> = types.iter().flatten().map(type_text).collect();
            return format!("<{}>", types.join(", "));
        }
        self.facts()
            .types
            .get(&pos)
            .map(|found| written_types(found))
            .unwrap_or_default()
    }
}

/// Found types in `< >`, nothing when 1 of them does not fit every use.
fn written_types(types: &[Written]) -> String {
    let mut texts = Vec::with_capacity(types.len());
    for ty in types {
        match ty {
            Written::Is(ty) => texts.push(ty.clone()),
            Written::Varies => return String::new(),
        }
    }
    if texts.is_empty() {
        return String::new();
    }
    format!("<{}>", texts.join(", "))
}

/// A type in front of a case or a struct value: an optional type as the
/// `Option` it is, like `Option<R>` for `R?`.
fn prefix(ty: &str) -> String {
    match ty.strip_suffix('?') {
        Some(inner) => format!("Option<{inner}>"),
        None => ty.to_string(),
    }
}
