use std::{ffi::c_void, slice::from_raw_parts, str::from_utf8};

use super::{Error, Origin, Pos, Scan, Token, TokenKind};

#[repr(C)]
struct Event {
    text: *const u8,
    length: usize,
    start: usize,
    end: usize,
    line: usize,
    column: usize,
    last_line: usize,
    low: u64,
    high: u64,
    real: f64,
    kind: u8,
}

struct Reader {
    origin: Origin,
    result: Scan,
}

unsafe extern "C" {
    fn hl_scan(
        source: *const u8,
        length: usize,
        reader: *mut c_void,
        receive: unsafe extern "C" fn(*mut c_void, &Event),
    );
}

unsafe extern "C" fn receive(reader: *mut c_void, event: &Event) {
    // The scanner calls back synchronously and owns the text until it returns.
    let reader = unsafe { &mut *reader.cast::<Reader>() };
    let result = &mut reader.result;
    let pos = Pos { origin: reader.origin, line: event.line, column: event.column };
    let range = event.start..event.end;
    let text = || {
        if event.length == 0 {
            return String::new();
        }
        let bytes = unsafe { from_raw_parts(event.text, event.length) };
        from_utf8(bytes).expect("lexer text is UTF-8").to_owned()
    };
    let kind = include!(concat!(env!("OUT_DIR"), "/tokens.rs"));
    result.tokens.push(Token { kind, pos, range, last_line: event.last_line });
}

pub fn scan(source: &str, origin: Origin) -> Scan {
    let mut reader = Reader {
        origin,
        result: Scan { tokens: Vec::new(), comments: Vec::new(), error: None },
    };
    // Neither the source nor the reader escapes this call.
    unsafe { hl_scan(source.as_ptr(), source.len(), (&raw mut reader).cast(), receive) };
    reader.result
}

pub fn is_name(text: &str) -> bool {
    let result = scan(text, Origin::Program);
    result.error.is_none() && result.tokens.len() == 2
        && matches!(&result.tokens[0].kind, TokenKind::Ident(name) if name == text)
}
