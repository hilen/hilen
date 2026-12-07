mod ast;
mod check;
mod codegen;
mod error;
mod lexer;
mod link;
mod lsp;
mod parser;

use std::{env::args, fs::read_to_string, path::Path, process::ExitCode};

use crate::{
    check::check, codegen::compile, error::Error, lexer::lex, link::link, lsp::serve, parser::parse,
};

/// The word after `math` that starts the language server.
const SERVER: &str = "lsp";

fn main() -> ExitCode {
    let mut arguments = args().skip(1);
    let (Some(first), None) = (arguments.next(), arguments.next()) else {
        eprintln!("usage: math <file.math>\n       math lsp");
        return ExitCode::from(2);
    };
    let outcome = if first == SERVER {
        serve().map_err(|error| error.describe("math lsp"))
    } else {
        build(Path::new(&first)).map_err(|error| error.describe(&first))
    };
    match outcome {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("{message}");
            ExitCode::FAILURE
        }
    }
}

fn build(source: &Path) -> Result<(), Error> {
    if source.extension().is_none_or(|ending| ending != "math") {
        return Err(Error::new("a source file must end in `.math`"));
    }
    let text = read_to_string(source)
        .map_err(|error| Error::new(format!("cannot read the file: {error}")))?;
    let program = parse(lex(&text)?)?;
    check(&program)?;
    let object = compile(&program)?;
    link(&object, &source.with_extension(""))
}
