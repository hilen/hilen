use std::fs::{copy, create_dir_all, read_dir, write};

use tempfile::TempDir;

use super::{folder, run_in};

pub(super) fn project(source: &str, extra: &[(&str, &str)]) -> TempDir {
    let dir = folder(extra);
    let compiler = dir.path().join("compiler");
    create_dir_all(dir.path().join("std")).unwrap();
    for file in ["std/json.hl", "std/functions.hl"] {
        copy(file, dir.path().join(file)).unwrap();
    }
    create_dir_all(&compiler).unwrap();
    for entry in read_dir("compiler").unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_some_and(|ext| ext == "hl" || ext == "toml") {
            copy(&path, compiler.join(path.file_name().unwrap())).unwrap();
        }
    }
    let app = dir.path().join("app");
    create_dir_all(&app).unwrap();
    write(app.join("hilen.toml"), "[package]\nname = \"app\"\n[dependencies]\ncompiler = { path = \"../compiler\" }\n").unwrap();
    write(app.join("main.hl"), source).unwrap();
    dir
}

#[test]
fn hilen_parses_its_own_sources_and_keeps_locations() {
    let source = r#"check -> Result {
    names = read_folder("compiler")?
    for name in names {
        if name.ends_with(".hl") and name != "export.hl" {
            code = read_file(join_path("compiler", name.clone()))?
            tree = compiler.parse_source(code)?
            root = tree.nodes[tree.nodes.count - 1]
            if root.kind != compiler.SyntaxKind.Program or root.parts.is_empty {
                return Err(name)
            }
        }
    }
    sample = compiler.parse_source("// hello\nmain \{ print(2 + 3 * 4) }")?
    print(sample.comments.count)
    print(sample.tokens[0].start.line)
    for node in sample.nodes {
        if node.kind == compiler.SyntaxKind.Binary {
            print(sample.tokens[node.token].kind)
        }
    }
    Ok
}

main {
    print(check())
    compiler.parse_source("main \{") {
        Ok(_) print(false)
        Err(why) print(why.starts_with("1:"))
    }
}"#;
    let dir = project(source, &[]);
    assert_eq!(run_in(&dir, "app"), "1\n2\nStar\nPlus\nOk\ntrue\n");
}
