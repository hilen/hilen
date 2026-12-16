use std::{
    collections::BTreeSet,
    fs::{read, read_to_string, write},
    process::Command,
};

use object::{File, Object, ObjectSymbol};

use super::{folder, run_in};

#[test]
fn the_hilen_reader_matches_the_rust_reader_across_objects() {
    let source = r#"main {
    files = ["a.o" "b.o"]
    print(compiler.small_list("names.tbd", "arm64-macos", files))
    print(compiler.small_list("bad.tbd", "arm64-macos", ["bad.o"]))
    print(compiler.small_list("missing.tbd", "arm64-macos", ["absent.o"]))
}"#;
    let dir = folder(&[
        (
            "compiler/hilen.toml",
            include_str!("../../compiler/hilen.toml"),
        ),
        (
            "compiler/export.hl",
            include_str!("../../compiler/export.hl"),
        ),
        ("compiler/macho.hl", include_str!("../../compiler/macho.hl")),
        (
            "app/hilen.toml",
            "[package]\nname = \"app\"\n[dependencies]\ncompiler = { path = \"../compiler\" }\n",
        ),
        ("app/main.hl", source),
        (
            "a.c",
            "extern int local(void); extern int puts(const char *); int main(void) { return puts(\"ok\") + local(); }",
        ),
        (
            "b.c",
            "extern int puts(const char *); extern int getchar(void); int local(void) { return puts(\"again\") + getchar(); }",
        ),
    ]);
    let mut needed = BTreeSet::new();
    let mut defined = BTreeSet::new();
    for name in ["a", "b"] {
        let status = Command::new("cc")
            .current_dir(dir.path())
            .args(["-arch", "arm64", "-c", &format!("{name}.c")])
            .status()
            .unwrap();
        assert!(status.success());
        let bytes = read(dir.path().join(format!("{name}.o"))).unwrap();
        let file = File::parse(bytes.as_slice()).unwrap();
        for symbol in file.symbols() {
            let name = symbol.name().unwrap().to_string();
            if symbol.is_undefined() {
                needed.insert(name);
            } else if symbol.is_global() {
                defined.insert(name);
            }
        }
        write(dir.path().join("bad.o"), &bytes[..40]).unwrap();
    }
    let names = needed.difference(&defined).cloned().collect::<Vec<_>>();
    assert!(names.iter().any(|name| name == "_puts"));
    assert!(!names.iter().any(|name| name == "_local"));
    assert_eq!(run_in(&dir, "app"), "Some(\"names.tbd\")\nNone\nNone\n");
    let list = read_to_string(dir.path().join("names.tbd")).unwrap();
    assert!(
        list.contains(&format!("symbols: [ {} ]", names.join(", "))),
        "{list}"
    );
    assert!(!dir.path().join("bad.tbd").exists());
}
