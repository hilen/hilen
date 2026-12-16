use std::fs::write;

use super::{error, error_in, folder, run_in};

#[test]
fn embedded_files_are_relative_and_changes_rebuild_the_program() {
    let source = r#"WORDS = embed_text("words.txt")
DATA = embed_bytes("data.bin")
main {
    print(WORDS)
    print(DATA)
    print(embed_bytes("empty").count)
}"#;
    let dir = folder(&[
        ("src/main.hl", source),
        ("src/words.txt", "one"),
        ("src/empty", ""),
    ]);
    let data = dir.path().join("src/data.bin");
    write(&data, [0, 255]).unwrap();
    assert_eq!(run_in(&dir, "src/main.hl"), "one\n[0 255]\n0\n");
    write(&data, [1, 128]).unwrap();
    assert_eq!(run_in(&dir, "src/main.hl"), "one\n[1 128]\n0\n");
    write(dir.path().join("src/words.txt"), "two").unwrap();
    assert_eq!(run_in(&dir, "src/main.hl"), "two\n[1 128]\n0\n");
}

#[test]
fn embedding_checks_paths_and_text() {
    let dir = folder(&[("main.hl", r#"main { print(embed_text("bad")) }"#)]);
    assert!(error_in(&dir, &["run", "main.hl"]).contains("cannot embed"));
    write(dir.path().join("bad"), [255]).unwrap();
    assert!(error_in(&dir, &["run", "main.hl"]).contains("invalid UTF-8"));
    assert!(error("main { path = \"bad\"\n print(embed_bytes(path)) }").contains("string literal"));
}
