use super::{Parser, unexpected};
use crate::{
    ast::binding::Binding,
    ast::{Body, CHandle, FREES, Foreign, Function, Import, Named, PARAM, Program, TEXT},
    error::Error,
    lexer::{Token, TokenKind},
};

const C: &str = "C";
const LINE: &str = "a C function, a handle type like `SQLite3 = sqlite3 *`, a constant or `}`";
/// The mistake of a block that names no header.
const NO_HEADER: &str = "an `import C` block names the C headers of what it holds in `< >`, like `import C <string.h> {` or `import C \"sqlite3\" <sqlite3.h> {`";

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
        let mut headers = Vec::new();
        while self.peek() == &TokenKind::Less {
            headers.push(self.header()?);
        }
        let Token {
            kind, pos: brace, ..
        } = self.advance();
        if kind != TokenKind::LeftBrace {
            return Err(unexpected(
                "a C header in `< >`, like `<string.h>`",
                &kind,
                brace,
            ));
        }
        if headers.is_empty() {
            return Err(Error::at(brace, NO_HEADER));
        }
        let block = program.imports.len();
        let mut handles = Vec::new();
        let mut frees: Option<Named> = None;
        while !self.eat(&TokenKind::RightBrace) {
            if matches!(self.peek(), TokenKind::Ident(_)) && self.peek_at(1) == &TokenKind::Colon {
                let function = self.c_constant(block)?;
                program.functions.push(function);
                continue;
            }
            if self.capital_at(0) {
                handles.push(self.c_handle()?);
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
                frees = Some(Named {
                    name,
                    pos,
                    default: None,
                });
                continue;
            }
            let function = self.c_function(block)?;
            program.functions.push(function);
        }
        program.imports.push(Import {
            library,
            headers,
            pos,
            handles,
            frees,
            whole: start..self.read_to(),
        });
        Ok(())
    }

    /// A header of C in `< >`, like `<sqlite3.h>` or `<sys/stat.h>`.
    fn header(&mut self) -> Result<String, Error> {
        let Token { pos, range, .. } = self.advance();
        let start = range.end;
        while !matches!(
            self.peek(),
            TokenKind::Greater | TokenKind::LeftBrace | TokenKind::End
        ) && !self.line_ends()
        {
            self.notes.header_tokens.push(self.at);
            self.advance();
        }
        let end = self.start();
        if self.peek() != &TokenKind::Greater || self.line_ends() {
            return Err(Error::at(
                pos,
                "a C header ends with `>`, like `<string.h>`",
            ));
        }
        self.notes.header_tokens.push(self.at);
        self.advance();
        let name = &self.text[start..end];
        let fits = |c: char| c.is_ascii_alphanumeric() || "_-+./".contains(c);
        if name.is_empty() || !name.chars().all(fits) {
            return Err(Error::at(
                pos,
                format!(
                    "`{name}` is no name of a C header, a header is named like `string.h` or `sys/stat.h`"
                ),
            ));
        }
        Ok(name.to_string())
    }

    /// A handle type and its C type, like `SQLite3 = sqlite3 *`.
    fn c_handle(&mut self) -> Result<CHandle, Error> {
        let (name, pos) = self.name("a handle type")?;
        let wrong = || {
            Error::at(
                pos,
                format!(
                    "`{name}` starts with a capital letter, so it is a handle type and its C type stands behind a `=`, like `{name} = {} *`. The name of a C function starts with a small letter",
                    name.to_lowercase()
                ),
            )
        };
        if self.ends_line() || !self.eat(&TokenKind::Equals) {
            return Err(wrong());
        }
        let start = self.start();
        while !self.ends_line() {
            self.advance();
        }
        let written = &self.text[start..self.read_to()];
        let c_type = written.split_whitespace().collect::<Vec<_>>().join(" ");
        let fits = |c: char| c.is_ascii_alphanumeric() || " _*".contains(c);
        if c_type.is_empty() || !c_type.chars().all(fits) {
            return Err(Error::at(
                pos,
                format!(
                    "`{c_type}` is no C type of a handle, a C type is written like `sqlite3 *`"
                ),
            ));
        }
        Ok(CHandle { name, pos, c_type })
    }

    /// A constant of C and its type, like `SQLITE_TRANSIENT: Destructor`.
    fn c_constant(&mut self, block: usize) -> Result<Function, Error> {
        let start = self.start();
        let (name, pos) = self.name("a C constant")?;
        self.advance();
        let result = self.plain_type("a type")?;
        let head = start..self.read_to();
        self.line_done()?;
        Ok(Function {
            name,
            pos,
            types: Vec::new(),
            params: Vec::new(),
            result: Some(result),
            body: Body::Foreign(Foreign {
                block,
                outs: Vec::new(),
                constant: true,
            }),
            whole: head.clone(),
            head,
            asynchronous: false,
            on_type: None,
            receiver: None,
        })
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

    /// The head of a C function, like `strlen Text -> U64`, or with `fn`
    /// and its parameters written, like `fn strlen(a: Text) -> U64`.
    fn c_function(&mut self, block: usize) -> Result<Function, Error> {
        let start = self.start();
        self.eat(&TokenKind::Fn);
        let Token { kind, pos, .. } = self.advance();
        let TokenKind::Ident(name) = kind else {
            return Err(unexpected(LINE, &kind, pos));
        };
        let mut params = Vec::new();
        let mut outs = Vec::new();
        if self.peek() == &TokenKind::LeftParen {
            self.advance();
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
                    details: None,
                    name: param,
                    pos: at,
                    ty,
                    mutable: false,
                    lent: false,
                    unnamed: false,
                });
                outs.push(out);
                if !self.eat(&TokenKind::Comma) {
                    break;
                }
            }
            self.expect(&TokenKind::RightParen, "`,` or `)`")?;
        } else if self.type_at(0) {
            let ty = self.plain_type("a type")?;
            params.push(Binding {
                details: None,
                name: PARAM.to_string(),
                pos: ty.pos,
                ty,
                mutable: false,
                lent: false,
                unnamed: true,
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
            body: Body::Foreign(Foreign {
                block,
                outs,
                constant: false,
            }),
            whole: head.clone(),
            head,
            asynchronous: false,
            on_type: None,
            receiver: None,
        })
    }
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
            "import C \"sqlite3\" <sqlite3.h> {\n    SQLite3 = sqlite3 *\n    Destructor = sqlite3_destructor_type\n    SQLITE_TRANSIENT: Destructor\n    sqlite3_free frees Text\n    sqlite3_open(filename: Text, db -> SQLite3?) -> I32\n    sqlite3_close SQLite3 -> I32\n    sqlite3_initialize -> I32\n}\n",
        );
        let [block] = program.imports.as_slice() else {
            panic!("1 block");
        };
        assert_eq!(block.library.as_deref(), Some("sqlite3"));
        assert_eq!(block.headers, ["sqlite3.h"]);
        assert_eq!(block.handles[0].name, "SQLite3");
        assert_eq!(block.handles[0].c_type, "sqlite3 *");
        assert_eq!(block.handles[1].c_type, "sqlite3_destructor_type");
        assert_eq!(
            block.frees.as_ref().map(|frees| frees.name.as_str()),
            Some("sqlite3_free")
        );
        let names: Vec<&str> = program.functions.iter().map(|f| f.name.as_str()).collect();
        assert_eq!(
            names,
            [
                "SQLITE_TRANSIENT",
                "sqlite3_open",
                "sqlite3_close",
                "sqlite3_initialize"
            ]
        );
        let Body::Foreign(constant) = &program.functions[0].body else {
            panic!("a C constant");
        };
        assert!(constant.constant && program.functions[0].params.is_empty());
        let Body::Foreign(open) = &program.functions[1].body else {
            panic!("a C function");
        };
        assert!(!open.constant);
        assert_eq!(open.outs, [false, true]);
        assert_eq!(program.functions[2].params[0].name, "a");
        assert!(program.functions[3].params.is_empty());
    }

    #[test]
    fn a_head_can_be_written_out() {
        let program = read(
            "import C <string.h> <time.h> {\n    fn strlen(text: Text) -> U64\n    fn time_now() -> I64\n}\n",
        );
        assert_eq!(program.imports[0].headers, ["string.h", "time.h"]);
        let names: Vec<&str> = program.functions.iter().map(|f| f.name.as_str()).collect();
        assert_eq!(names, ["strlen", "time_now"]);
        assert_eq!(program.functions[0].params[0].name, "text");
        assert!(program.functions[1].params.is_empty());
    }

    #[test]
    fn a_block_with_no_library_is_the_c_library_of_the_system() {
        let program = read("import C <sys/stat.h> {\n    umask U32 -> U32\n}\n");
        assert_eq!(program.imports[0].library, None);
        assert_eq!(program.imports[0].headers, ["sys/stat.h"]);
    }

    #[test]
    fn a_wrong_line_in_a_block_is_refused() {
        assert_eq!(
            refused("import Rust {\n}\n"),
            "`import` takes C functions, so `C` stands behind it"
        );
        assert_eq!(
            refused("import C <stdio.h> {\n    puts Text -> I32 { 0 }\n}\n"),
            "`puts` is a C function, so it has no body"
        );
        assert_eq!(
            refused("import C <SDL.h> {\n    SDL_Init(flags: U32, x: U32)\n}\n"),
            "`SDL_Init` starts with a capital letter, so it is a handle type and its C type stands behind a `=`, like `SDL_Init = sdl_init *`. The name of a C function starts with a small letter"
        );
        assert_eq!(
            refused("import C <sqlite3.h> {\n    SQLite3\n}\n"),
            "`SQLite3` starts with a capital letter, so it is a handle type and its C type stands behind a `=`, like `SQLite3 = sqlite3 *`. The name of a C function starts with a small letter"
        );
        assert_eq!(
            refused("import C <stdlib.h> {\n    free frees F64\n}\n"),
            "a C function frees only a `Text`, like `free frees Text`"
        );
        assert_eq!(
            refused("import C \"lib/x\" <x.h> {\n}\n"),
            "`lib/x` is no name of a C library, a library is named like `sqlite3`, with no `lib` and no path"
        );
    }

    #[test]
    fn a_block_names_its_headers() {
        let no_header = "an `import C` block names the C headers of what it holds in `< >`, like `import C <string.h> {` or `import C \"sqlite3\" <sqlite3.h> {`";
        assert_eq!(
            refused("import C {\n    strlen Text -> U64\n}\n"),
            no_header
        );
        assert_eq!(refused("import C \"sqlite3\" {\n}\n"), no_header);
        assert_eq!(
            refused("import C <string.h {\n}\n"),
            "a C header ends with `>`, like `<string.h>`"
        );
        assert_eq!(
            refused("import C <a b.h> {\n}\n"),
            "`a b.h` is no name of a C header, a header is named like `string.h` or `sys/stat.h`"
        );
    }
}
