use std::{fs::{read_dir, read_to_string}, path::Path};

use super::{Program, native, parse_rust};
use crate::{error::Origin, lexer::lex};

fn compare(name: &str, source: &str) -> bool {
    let tokens = lex(source, Origin::File(3)).unwrap();
    let mut expected = Program::default();
    let mut actual = Program::default();
    let rust = parse_rust(source, tokens.clone(), &mut expected);
    let parsed = native::parse(source, &tokens, &mut actual);
    let Ok(notes) = rust else {
        assert!(parsed.is_none(), "accepted invalid source {name}");
        return false;
    };
    let got = parsed.unwrap_or_else(|| panic!("Hilen rejected {name}"));
    assert_eq!(got, notes, "formatting of {name}");
    assert_eq!(actual.lent, expected.lent, "borrows of {name}");
    macro_rules! fields {
        ($($field:ident),*) => {
            $(
                assert_eq!(actual.$field.len(), expected.$field.len(), "{} in {name}", stringify!($field));
                for (i, (left, right)) in actual.$field.iter().zip(&expected.$field).enumerate() {
                    if left != right {
                        let a = format!("{left:#?}");
                        let b = format!("{right:#?}");
                        let line = a.lines().zip(b.lines()).position(|(a, b)| a != b).unwrap_or(0);
                        let context = |s: &str| s.lines().skip(line.saturating_sub(4)).take(10).collect::<Vec<_>>().join("\n");
                        panic!("{} {i} in {name}\nHilen {}\nRust {}", stringify!($field), context(&a), context(&b));
                    }
                }
            )*
        };
    }
    fields!(functions, structs, constants, impls, tests, imports);
    true
}

fn sources(dir: &Path) -> (usize, usize) {
    let mut valid = 0;
    let mut rejected = 0;
    for entry in read_dir(dir).unwrap() {
        let entry = entry.unwrap();
        let path = entry.path();
        let kind = entry.file_type().unwrap();
        if kind.is_dir() && !matches!(entry.file_name().to_str(), Some("target" | ".git" | ".venv")) {
            let (good, bad) = sources(&path);
            valid += good;
            rejected += bad;
        } else if kind.is_file() && path.extension().is_some_and(|ext| ext == "hl") {
            if compare(&path.display().to_string(), &read_to_string(&path).unwrap()) {
                valid += 1;
            } else {
                assert_eq!(path.file_name().unwrap(), "export.hl", "{}", path.display());
                rejected += 1;
            }
        }
    }
    (valid, rejected)
}

#[test]
fn syntax_trees_match() {
    let (valid, rejected) = sources(Path::new(env!("CARGO_MANIFEST_DIR")));
    assert!(valid > 0);
    println!("compared {valid} syntax trees and {rejected} rejected inputs");
}

#[test]
fn list_minus_matches() {
    for source in [
        "main { print([5 -7 2]) }",
        "main { print([5 - 7 2]) }",
        "main { print([1: 5 -7: 2]) }",
        "main { print(Array.new(5 -7, 2)) }",
    ] {
        assert!(compare(source, source));
    }
}

#[test]
fn syntax_edges_match() {
    for source in [
        "main { p: Pair<I64>= x\n print(-a^b^c + x * 4) }",
        "main { print(x { Some(Circle(r)) r _ 0 }) }",
        "main { print(Thing(4 -3))\n print(a < b <= c and not d) }",
        "fn work(mut x: [Text: ((I64, I64) -> I64) -> Text]) -> Text { return x }",
        "main { f = fn[&x](a: I64) -> I64 { x + a }\n send(&f) }",
        "main { if ready { return } else if done { break } }",
        "Foo<T, U = [T]> { name: Named<Text> = \"abc\" flag: Flag }",
        "test fn works() { expect(2 + 3 == 5) }",
        "main { let x = 1 else { return }\n x++ }",
        "main {", "main { f( }", "Bad { field: [I64 }", "import C { x }",
    ] {
        compare(source, source);
    }
}
