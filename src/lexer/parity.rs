use std::{
    fs::{read_dir, read_to_string},
    path::Path,
};

use super::{Origin, Scan, bootstrap, native};

fn compare(name: &str, source: &str) {
    let origin = Origin::File(3);
    let expected = bootstrap::scan(source, origin);
    let actual = native::scan(source, origin);
    for (index, (got, want)) in actual.tokens.iter().zip(&expected.tokens).enumerate() {
        assert_eq!(got, want, "{name} at token {index}");
    }
    assert_eq!(actual.tokens.len(), expected.tokens.len(), "{name}");
    assert_eq!(actual.comments, expected.comments, "{name}");
    let error = |scan: Scan| scan.error.map(|error| (error.pos(), error.message().to_string()));
    assert_eq!(error(actual), error(expected), "{name}");
}

fn sources(dir: &Path) -> usize {
    let mut count = 0;
    for entry in read_dir(dir).unwrap() {
        let entry = entry.unwrap();
        let path = entry.path();
        let kind = entry.file_type().unwrap();
        if kind.is_dir() && !matches!(entry.file_name().to_str(), Some("target" | ".git" | ".venv")) {
            count += sources(&path);
        } else if kind.is_file() && path.extension().is_some_and(|ext| ext == "hl") {
            compare(&path.display().to_string(), &read_to_string(path).unwrap());
            count += 1;
        }
    }
    count
}

#[test]
fn all_hilen_sources_match() {
    let count = sources(Path::new(env!("CARGO_MANIFEST_DIR")));
    assert!(count > 0);
    println!("compared {count} Hilen files");
}

#[test]
fn numbers_text_and_recovery_match() {
    for source in [
        "", "a\0b", "#!/usr/bin/env hl\r\nmain {}", "// ą\n  a\u{2003}b",
        "#!/usr/bin/env hl\u{2003}\nmain {}", "#!/usr/bin/env hlextra\nmain {}",
        "340282366920938463463374607431768211455 340282366920938463463374607431768211456",
        "1..=4 3.14e-2i 1E+20 44in 2e- 0.1 1e500",
        "'a' '\\n' '\\\\' '\\'' 'ė' '🍐' x", "'\\z' x", "'' x", "'a x",
        "`hello\n   a\n  `", "`\n a\n  ` x", "`open", "``", "`\n\n`",
        "#``#", "#`open`", "##`one `# two`## next", "#name",
        r#"main {
    print(#`literal `text`
        `with {braces}`
    `#)
}"#,
        "\"a {f(Point { x: 1 })} b {\"{x}\"} done\"",
        "\"one {x\nnext", "\"open", "\"bad\\q\" name", "🍐... @ a // ok",
        "if else match self while for break continue return true false and or not xor shl shr in import static fn struct enum impl const let mut",
        "(){}[]?&!,:; -> => . .. ..= = == != < <= > >= + += ++ - * / % ^",
    ] {
        compare(source, source);
    }
    for text in ["", "_", "_2", "1a", "foo", "a b", "foo ", "foo//", "if", "self", "match", "ė"] {
        assert_eq!(native::is_name(text), bootstrap::is_name(text), "{text}");
    }
}
