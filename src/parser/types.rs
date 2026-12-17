//! The types of a source: a name, and behind the name of a template struct
//! its types in `< >`.

use super::{Parser, unexpected};
use crate::{
    ast::{self, ARRAY, DICTIONARY, List, Named, OPTION, TypeName},
    error::{Error, Pos},
    lexer::{Token, TokenKind},
    names::starts_capital,
};

/// An array or a dictionary type, named the way `[F64]` and `[Ip: F64]` write
/// it.
pub(super) fn list_type(list: List, pos: Pos) -> TypeName {
    let name = match &list {
        List::Array(of) => format!("[{}]", shown(of)),
        List::Dict(key, value) => format!("[{}: {}]", shown(key), shown(value)),
        List::Function(..) => String::new(),
    };
    TypeName {
        library: None,
        name,
        pos,
        args: Vec::new(),
        list: Some(list),
    }
}

/// `Array<F64>` or `Dictionary<K, V>`, the long names of `[F64]` and `[K: V]`,
/// with the types `args` written in its `< >`.
pub(super) fn long_list_type(name: &str, args: Vec<TypeName>, pos: Pos) -> Result<TypeName, Error> {
    let mut args = args.into_iter();
    let list = match (name, args.next(), args.next(), args.next()) {
        (ARRAY, Some(of), None, None) => List::Array(Box::new(of)),
        (DICTIONARY, Some(key), Some(value), None) => List::Dict(Box::new(key), Box::new(value)),
        (ARRAY, ..) => {
            return Err(Error::at(pos, "`Array` takes 1 type, like `Array<F64>`"));
        }
        _ => {
            return Err(Error::at(
                pos,
                "`Dictionary` takes 2 types, like `Dictionary<Text, F64>`",
            ));
        }
    };
    Ok(list_type(list, pos))
}

/// The type of a function that takes values of the types `takes` and
/// gives one of the type `gives`.
pub(super) fn function_type(takes: Vec<TypeName>, gives: TypeName, pos: Pos) -> TypeName {
    let taken: Vec<String> = takes.iter().map(shown).collect();
    let one = matches!(takes.as_slice(), [only] if !matches!(only.list, Some(List::Function(..))));
    let name = ast::function_type(&taken, one, &shown(&gives));
    TypeName {
        library: None,
        name,
        pos,
        args: Vec::new(),
        list: Some(List::Function(takes, Box::new(gives))),
    }
}

/// A type as a message writes it, like `Pair<F64>`.
fn shown(ty: &TypeName) -> String {
    if ty.list.is_some() || ty.args.is_empty() {
        return ty.name.clone();
    }
    let args: Vec<String> = ty.args.iter().map(shown).collect();
    format!("{}<{}>", ty.name, args.join(", "))
}

impl Parser<'_> {
    /// How many tokens after the next one the token behind the `< >` of
    /// declared type names stands, when they start `ahead` tokens after the
    /// next one, like the `<Key, Value>` of `Table<Key, Value>`. With no
    /// such `< >` it is `ahead` itself.
    pub(super) fn behind_declared(&self, ahead: usize) -> usize {
        declared_end(&self.tokens[self.at..], ahead)
    }

    /// The type names declared in `< >` behind the name of a struct or a
    /// function, like the `<Key, Value>` of `Table<Key, Value>`. None are
    /// there with no `<`.
    pub(super) fn declared(&mut self, defaults: bool) -> Result<Vec<Named>, Error> {
        let mut types = Vec::new();
        if self.peek() != &TokenKind::Less {
            return Ok(types);
        }
        self.notes.type_brackets.push(self.at);
        let open = self.advance().pos;
        if self.peek() == &TokenKind::Greater {
            return Err(Error::at(
                open,
                "a `< >` behind a name holds the names of its types, like `<Key, Value>`",
            ));
        }
        loop {
            let (name, pos) = self.name("a type name")?;
            let default = if defaults && self.eat(&TokenKind::Equals) {
                Some(self.type_name("a default type")?)
            } else {
                if types
                    .last()
                    .is_some_and(|last: &Named| last.default.is_some())
                {
                    return Err(Error::at(
                        pos,
                        "a required type must come before default types",
                    ));
                }
                None
            };
            types.push(Named { name, pos, default });
            if !self.eat(&TokenKind::Comma) {
                break;
            }
        }
        self.notes.type_brackets.push(self.at);
        self.expect(&TokenKind::Greater, "`,` or `>`")?;
        Ok(types)
    }

    /// A type: a name, and behind the name of a template struct its types
    /// in `< >`, like `Pair<F64>` or `Table<Text, F64>`. An array type is `[F64]` and a
    /// dictionary type `[Ip: F64]`. A `?` behind a type makes it optional:
    /// `F64?` is `Option<F64>`.
    pub(super) fn type_name(&mut self, wanted: &str) -> Result<TypeName, Error> {
        // The types of several values of a function stand in `( )`.
        if self.peek() == &TokenKind::LeftParen {
            let pos = self.advance().pos;
            let mut takes = Vec::new();
            while self.peek() != &TokenKind::RightParen {
                takes.push(self.type_name("a type")?);
                if !self.eat(&TokenKind::Comma) {
                    break;
                }
            }
            self.expect(&TokenKind::RightParen, "`,` or `)`")?;
            self.expect(&TokenKind::Arrow, "`->`")?;
            let gives = self.type_name("a type")?;
            return Ok(function_type(takes, gives, pos));
        }
        let ty = self.plain_type(wanted)?;
        if self.peek() != &TokenKind::Arrow {
            return Ok(ty);
        }
        self.advance();
        let gives = self.type_name("a type")?;
        let pos = ty.pos;
        Ok(function_type(vec![ty], gives, pos))
    }

    /// A type that is no function: in the head of a function the `->`
    /// behind the type of its 1 value starts what the function gives.
    pub(super) fn plain_type(&mut self, wanted: &str) -> Result<TypeName, Error> {
        let ty = if self.peek() == &TokenKind::LeftBracket {
            self.list_type()?
        } else {
            self.named_type(wanted)?
        };
        if self.peek() != &TokenKind::Question {
            return Ok(ty);
        }
        self.advance();
        Ok(TypeName {
            library: None,
            name: OPTION.to_string(),
            pos: ty.pos,
            args: vec![ty],
            list: None,
        })
    }

    fn named_type(&mut self, wanted: &str) -> Result<TypeName, Error> {
        let library = if self.library_at(0) {
            let (library, _) = self.name(wanted)?;
            self.expect(&TokenKind::Dot, "`.`")?;
            Some(library)
        } else {
            None
        };
        let (mut name, pos) = self.name(wanted)?;
        // A case behind its enum, like the `Move.Turn` of
        // `Builder<Move.Turn>`.
        if starts_capital(&name) && self.peek() == &TokenKind::Dot && self.capital_at(1) {
            self.advance();
            let (case, _) = self.name("a case")?;
            name = format!("{name}.{case}");
        }
        let mut args = Vec::new();
        if self.peek() == &TokenKind::Less {
            self.notes.type_brackets.push(self.at);
            self.advance();
            loop {
                args.push(self.type_name("a type")?);
                if !self.eat(&TokenKind::Comma) {
                    break;
                }
            }
            self.close_type()?;
        }
        if library.is_none() && (name == ARRAY || name == DICTIONARY) {
            return long_list_type(&name, args, pos);
        }
        Ok(TypeName {
            library,
            name,
            pos,
            args,
            list: None,
        })
    }

    /// `[F64]` or `[Ip: F64]`, from its `[` on.
    fn list_type(&mut self) -> Result<TypeName, Error> {
        let pos = self.advance().pos;
        let first = self.type_name("a type")?;
        let list = if self.eat(&TokenKind::Colon) {
            let value = self.type_name("a type")?;
            List::Dict(Box::new(first), Box::new(value))
        } else {
            List::Array(Box::new(first))
        };
        self.expect(&TokenKind::RightBracket, "`]`")?;
        Ok(list_type(list, pos))
    }

    /// The `>` that ends the type in `< >`. A `>=` here is that `>` with a
    /// `=` typed right behind it, like in `p: Pair<F64>= q`, and the `=`
    /// stays as the next token.
    pub(super) fn close_type(&mut self) -> Result<(), Error> {
        match self.peek() {
            TokenKind::Greater => {
                self.notes.type_brackets.push(self.at);
                self.advance();
                Ok(())
            }
            TokenKind::GreaterEqual => {
                self.notes.type_brackets.push(self.at);
                let token = &mut self.tokens[self.at];
                token.kind = TokenKind::Equals;
                token.pos.column += 1;
                token.range.start += 1;
                Ok(())
            }
            _ => {
                let Token { kind, pos, .. } = self.advance();
                Err(unexpected("`>`", &kind, pos))
            }
        }
    }

    /// The token behind the type that starts `ahead` tokens after the next
    /// one: behind its name, or behind the `>` of its `< >`. A `>=` that
    /// ends the type has the `=` in it. None when no type starts there.
    pub(super) fn behind_type(&self, ahead: usize) -> Option<TokenKind> {
        if !self.type_at(ahead) {
            return None;
        }
        // An array or a dictionary type ends with the `]` of its `[`.
        if self.peek_at(ahead) == &TokenKind::LeftBracket {
            let mut at = ahead;
            let mut depth = 0_usize;
            loop {
                match self.peek_at(at) {
                    TokenKind::LeftBracket => depth += 1,
                    TokenKind::RightBracket if depth == 1 => break,
                    TokenKind::RightBracket => depth -= 1,
                    TokenKind::End => return None,
                    _ => {}
                }
                at += 1;
            }
            return self.behind_brackets(at + 1);
        }
        // A library in front of the name is 2 more tokens, it and its dot.
        let name = if self.library_at(ahead) {
            ahead + 2
        } else {
            ahead
        };
        self.behind_brackets(name + 1)
    }

    /// The token behind the `< >` of a type that can start `ahead` tokens
    /// after the next one. With no `<` there it is that token itself. None
    /// for a `<` that no `>` ends.
    pub(super) fn behind_brackets(&self, ahead: usize) -> Option<TokenKind> {
        let mut at = ahead;
        let mut open = 0_usize;
        loop {
            match self.peek_at(at) {
                TokenKind::Less => open += 1,
                TokenKind::Greater if open > 0 => open -= 1,
                TokenKind::GreaterEqual if open == 1 => return Some(TokenKind::Equals),
                TokenKind::Ident(_) | TokenKind::Comma if open > 0 => {}
                // The `?` of an optional type, like `F64?`, belongs to it.
                TokenKind::Question => {}
                other if open == 0 => return Some(other.clone()),
                _ => return None,
            }
            at += 1;
        }
    }
}

pub(crate) fn declared_end(tokens: &[Token], ahead: usize) -> usize {
    let kind = |at: usize| tokens.get(at).map_or(&TokenKind::End, |token| &token.kind);
    if kind(ahead) != &TokenKind::Less {
        return ahead;
    }
    let mut at = ahead + 1;
    loop {
        if !matches!(kind(at), TokenKind::Ident(_)) {
            return ahead;
        }
        match kind(at + 1) {
            TokenKind::Equals => {
                let mut depth = 1;
                at += 2;
                loop {
                    match kind(at) {
                        TokenKind::Less => depth += 1,
                        TokenKind::Greater if depth == 1 => return at + 1,
                        TokenKind::Greater => depth -= 1,
                        TokenKind::End | TokenKind::LeftBrace => return ahead,
                        _ => {}
                    }
                    at += 1;
                }
            }
            TokenKind::Comma => at += 2,
            TokenKind::Greater => return at + 2,
            _ => return ahead,
        }
    }
}
