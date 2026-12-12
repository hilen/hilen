use super::{Parser, unexpected};
use crate::{
    ast::{Binding, Body, FREES, Foreign, Function, Import, List, Named, PARAM, Program, TEXT},
    error::Error,
    lexer::{Token, TokenKind},
};

const C: &str = "C";
const LINE: &str = "a C function, a handle type like `SQLite3` or `}`";

impl Parser<'_> {
    pub(super) fn import(&mut self, program: &mut Program) -> Result<(), Error> {
        let start = self.start();
        let pos = self.expect(&TokenKind::Import, "`import`")?;
        let (language, at) = self.name("`C`")?;
        if language != C {
            return Err(Error::at(
                at,
                format!("`import` takes C functions, so `{C}` stands behind it"),
            ));
        }
        let library = if let TokenKind::Text(_) = self.peek() {
            let Token { kind, pos, .. } = self.advance();
            let TokenKind::Text(name) = kind else {
                return Err(unexpected("a C library", &kind, pos));
            };
            if name.is_empty()
                || !name
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || "_-+.".contains(c))
            {
                return Err(Error::at(
                    pos,
                    format!(
                        "`{name}` is no name of a C library, a library is named like `sqlite3`, with no `lib` and no path"
                    ),
                ));
            }
            Some(name)
        } else {
            None
        };
        self.expect(
            &TokenKind::LeftBrace,
            "a C library in quotes, like `\"sqlite3\"`, or `{`",
        )?;
        let block = program.imports.len();
        let mut handles = Vec::new();
        let mut frees: Option<Named> = None;
        while !self.eat(&TokenKind::RightBrace) {
            if self.capital_at(0) {
                let (name, pos) = self.name("a handle type")?;
                if !self.ends_line() {
                    return Err(Error::at(
                        pos,
                        format!(
                            "`{name}` starts with a capital letter, so it is a handle type and stands alone on its line, the name of a C function starts with a small letter"
                        ),
                    ));
                }
                handles.push(Named { name, pos });
                continue;
            }
            if matches!(self.peek_at(1), TokenKind::Ident(word) if word == FREES) {
                let (name, pos) = self.name("a C function")?;
                self.advance();
                let (freed, at) = self.name(&format!("`{TEXT}`"))?;
                if freed != TEXT {
                    return Err(Error::at(
                        at,
                        format!("a C function frees only a `{TEXT}`, like `{name} {FREES} {TEXT}`"),
                    ));
                }
                if let Some(first) = &frees {
                    return Err(Error::at(
                        pos,
                        format!(
                            "`{}` frees the texts of this block already, a block has 1 such line",
                            first.name
                        ),
                    ));
                }
                self.line_done()?;
                frees = Some(Named { name, pos });
                continue;
            }
            let function = self.c_function(block)?;
            program.functions.push(function);
        }
        program.imports.push(Import {
            library,
            pos,
            handles,
            frees,
            whole: start..self.read_to(),
        });
        Ok(())
    }

    fn ends_line(&self) -> bool {
        self.line_ends() || matches!(self.peek(), TokenKind::RightBrace | TokenKind::End)
    }

    fn line_done(&mut self) -> Result<(), Error> {
        if self.ends_line() {
            return Ok(());
        }
        let Token { kind, pos, .. } = self.advance();
        Err(unexpected("the end of the line", &kind, pos))
    }

    fn c_function(&mut self, block: usize) -> Result<Function, Error> {
        let start = self.start();
        let Token { kind, pos, .. } = self.advance();
        let TokenKind::Ident(name) = kind else {
            return Err(unexpected(LINE, &kind, pos));
        };
        let mut params = Vec::new();
        let mut outs = Vec::new();
        if self.peek() == &TokenKind::LeftParen {
            let open = self.advance().pos;
            while self.peek() != &TokenKind::RightParen {
                let (param, at) = self.name("a parameter name")?;
                let out = match self.peek() {
                    TokenKind::Arrow => {
                        self.advance();
                        true
                    }
                    _ => {
                        self.expect(&TokenKind::Colon, "`:` or `->`")?;
                        false
                    }
                };
                let ty = self.plain_type("a type")?;
                params.push(Binding {
                    name: param,
                    pos: at,
                    ty,
                });
                outs.push(out);
                if !self.eat(&TokenKind::Comma) {
                    break;
                }
            }
            self.expect(&TokenKind::RightParen, "`,` or `)`")?;
            match (params.as_slice(), outs.as_slice()) {
                ([], _) => {
                    return Err(Error::at(
                        open,
                        format!("`{name}` takes no parameters, so it has no `()`"),
                    ));
                }
                ([only], [false]) => {
                    return Err(one_in_parens(&name, only));
                }
                _ => {}
            }
        } else if self.type_at(0) {
            let ty = self.plain_type("a type")?;
            params.push(Binding {
                name: PARAM.to_string(),
                pos: ty.pos,
                ty,
            });
            outs.push(false);
        }
        let result = if self.eat(&TokenKind::Arrow) {
            Some(self.plain_type("a type")?)
        } else {
            None
        };
        let head = start..self.read_to();
        if !self.ends_line() {
            let Token { kind, pos, .. } = self.advance();
            let problem = match kind {
                TokenKind::LeftBrace | TokenKind::Equals => {
                    format!("`{name}` is a C function, so it has no body")
                }
                other => return Err(unexpected("the end of the line", &other, pos)),
            };
            return Err(Error::at(pos, problem));
        }
        Ok(Function {
            name,
            pos,
            types: Vec::new(),
            params,
            result,
            body: Body::Foreign(Foreign { block, outs }),
            whole: head.clone(),
            head,
            on_type: None,
        })
    }
}

fn one_in_parens(name: &str, only: &Binding) -> Error {
    let shown = match &only.ty.list {
        Some(List::Function(..)) => format!("({})", only.ty.name),
        _ => only.ty.name.clone(),
    };
    Error::at(
        only.pos,
        format!(
            "`{name}` takes 1 parameter, so it has only the type and no `()`, like `{name} {shown}`, and the parameter is `{PARAM}`"
        ),
    )
}

#[cfg(test)]
mod tests {
    use crate::{
        ast::{Body, Program},
        error::Origin,
        lexer::lex,
        parser::parse,
    };

    fn read(text: &str) -> Program {
        let mut program = Program::default();
        parse(text, lex(text, Origin::Program).unwrap(), &mut program).unwrap();
        program
    }

    fn refused(text: &str) -> String {
        let mut program = Program::default();
        match parse(text, lex(text, Origin::Program).unwrap(), &mut program) {
            Ok(_) => panic!("parsed: {text}"),
            Err(error) => error.message().to_string(),
        }
    }

    #[test]
    fn a_block_holds_handles_a_freeing_function_and_heads() {
        let program = read(
            "import C \"sqlite3\" {\n    SQLite3\n    sqlite3_free frees Text\n    sqlite3_open(filename: Text, db -> SQLite3?) -> I32\n    sqlite3_close SQLite3 -> I32\n    sqlite3_initialize -> I32\n}\n",
        );
        let [block] = program.imports.as_slice() else {
            panic!("1 block");
        };
        assert_eq!(block.library.as_deref(), Some("sqlite3"));
        assert_eq!(block.handles[0].name, "SQLite3");
        assert_eq!(
            block.frees.as_ref().map(|frees| frees.name.as_str()),
            Some("sqlite3_free")
        );
        let names: Vec<&str> = program.functions.iter().map(|f| f.name.as_str()).collect();
        assert_eq!(
            names,
            ["sqlite3_open", "sqlite3_close", "sqlite3_initialize"]
        );
        let Body::Foreign(open) = &program.functions[0].body else {
            panic!("a C function");
        };
        assert_eq!(open.outs, [false, true]);
        assert_eq!(program.functions[1].params[0].name, "a");
        assert!(program.functions[2].params.is_empty());
    }

    #[test]
    fn a_block_with_no_library_is_the_c_library_of_the_system() {
        let program = read("import C {\n    strlen Text -> U64\n}\n");
        assert_eq!(program.imports[0].library, None);
    }

    #[test]
    fn a_wrong_line_in_a_block_is_refused() {
        assert_eq!(
            refused("import Rust {\n}\n"),
            "`import` takes C functions, so `C` stands behind it"
        );
        assert_eq!(
            refused("import C {\n    strlen(text: Text) -> U64\n}\n"),
            "`strlen` takes 1 parameter, so it has only the type and no `()`, like `strlen Text`, and the parameter is `a`"
        );
        assert_eq!(
            refused("import C {\n    puts Text -> I32 { 0 }\n}\n"),
            "`puts` is a C function, so it has no body"
        );
        assert_eq!(
            refused("import C {\n    SDL_Init(flags: U32, x: U32)\n}\n"),
            "`SDL_Init` starts with a capital letter, so it is a handle type and stands alone on its line, the name of a C function starts with a small letter"
        );
        assert_eq!(
            refused("import C {\n    free frees R\n}\n"),
            "a C function frees only a `Text`, like `free frees Text`"
        );
        assert_eq!(
            refused("import C \"lib/x\" {\n}\n"),
            "`lib/x` is no name of a C library, a library is named like `sqlite3`, with no `lib` and no path"
        );
    }
}
