use std::{
    env::{split_paths, var, var_os},
    fs::{copy, create_dir_all, read_dir, read_to_string, remove_file, write},
    io::{Error, Result},
    path::{Path, PathBuf},
    process::Command,
};

use cc::Build;

fn compiler(out: &Path) -> Result<PathBuf> {
    if let Some(path) = var_os("HILEN_COMPILER") {
        return Ok(path.into());
    }
    if let Some(hl) = split_paths(&var_os("PATH").unwrap_or_default())
        .map(|folder| folder.join("hl"))
        .find(|path| path.is_file())
    {
        return Ok(hl);
    }
    let seed = out.join("seed");
    let status = Command::new(env!("CARGO"))
        .args(["build", "--locked", "--offline", "--bin", "hl", "--target-dir"])
        .arg(&seed)
        .env("HILEN_BOOTSTRAP", "1")
        .status()?;
    if !status.success() {
        return Err(Error::other("could not build the first Hilen compiler"));
    }
    Ok(seed.join("debug/hl"))
}

fn token_kinds(out: &Path) -> Result<()> {
    let source = read_to_string("compiler/lexer.hl")?;
    let kinds = source.split_once("LexKind {").and_then(|(_, rest)| rest.split_once('}'))
        .ok_or_else(|| Error::other("missing LexKind in compiler/lexer.hl"))?.0;
    let mut arms = String::from("match event.kind {\n");
    let mut ids = String::from("match kind {\n");
    for (index, kind) in kinds.split_whitespace().enumerate() {
        let payload = match kind {
            "Comment" => {
                arms.push_str(&format!("{index} => {{ result.comments.push(range); return; }},\n"));
                continue;
            }
            "Problem" => {
                arms.push_str(&format!("{index} => {{ result.error = Some(Error::at(pos, text())); return; }},\n"));
                continue;
            }
            "Ident" | "Text" | "TextStart" | "TextMiddle" | "TextEnd" => "(text())",
            "Byte" => "(event.low as u8)",
            "Whole" => "((u128::from(event.high) << 64) | u128::from(event.low))",
            "Number" | "Imaginary" => "(event.real)",
            _ => "",
        };
        arms.push_str(&format!("{index} => TokenKind::{kind}{payload},\n"));
        let fields = if payload.is_empty() { "" } else { "(..)" };
        ids.push_str(&format!("TokenKind::{kind}{fields} => {index},\n"));
    }
    arms.push_str("_ => unreachable!(\"invalid Hilen token\"),\n}");
    ids.push('}');
    write(out.join("token_ids.rs"), ids)?;
    write(out.join("tokens.rs"), arms)?;
    let checker = read_to_string("compiler/checker.hl")?;
    let forms = checker.split_once("TypeForm {").and_then(|(_, rest)| rest.split_once('}'))
        .ok_or_else(|| Error::other("missing TypeForm"))?.0;
    let forms = forms.split_whitespace().collect::<Vec<_>>().join(", ");
    write(out.join("forms.rs"), format!(
        "#[repr(u8)] #[derive(Clone, Copy, PartialEq)] enum Form {{ {forms} }}"
    ))?;
    let evaluation = read_to_string("compiler/evaluate.hl")?;
    let kinds = evaluation.split_once("FoldKind {").and_then(|(_, rest)| rest.split_once('}'))
        .ok_or_else(|| Error::other("missing FoldKind"))?.0;
    let cases = kinds.split_whitespace().collect::<Vec<_>>().join(", ");
    write(out.join("fold.rs"), format!(
        "#[repr(u8)] #[derive(Clone, Copy, PartialEq)] enum Kind {{ {cases} }}"
    ))?;
    let layout = read_to_string("compiler/layout.hl")?;
    let kinds = layout.split_once("LayoutKind {").and_then(|(_, rest)| rest.split_once('}'))
        .ok_or_else(|| Error::other("missing LayoutKind"))?.0;
    let cases = kinds.split_whitespace().collect::<Vec<_>>().join(", ");
    write(out.join("layout.rs"), format!(
        "#[repr(u8)] #[derive(Clone, Copy)] enum LayoutKind {{ {cases} }}"
    ))?;
    let syntax = read_to_string("compiler/syntax.hl")?;
    let names = syntax.split_once("SyntaxKind {").and_then(|(_, rest)| rest.split_once('}'))
        .ok_or_else(|| Error::other("missing SyntaxKind"))?.0;
    let mut variants = String::new();
    let mut tags = String::new();
    for name in names.split_whitespace() {
        variants.push_str(&format!("{name},"));
        tags.push_str(&format!("Kind::{name},"));
    }
    write(out.join("syntax.rs"), format!(
        "#[derive(Clone, Copy, PartialEq, Debug)] enum Kind {{ {variants} }}\nconst TAGS: &[Kind] = &[{tags}];"
    ))
}

fn typing_rules(out: &Path) -> Result<()> {
    let typing = read_to_string("compiler/typing.hl")?;
    let ownership = read_to_string("compiler/ownership.hl")?;
    let mut definitions = String::new();
    for name in [
        "OperandKind", "Operation", "ExpressionRule", "CallForm", "CallRule",
        "ArgumentKind", "ArgumentRule", "BodyRule", "ReturnRule", "CopyRule", "ListRule",
        "ValueRule", "TypeProblem", "FieldRule", "TreeRule", "ComparisonRule",
        "MoveRule", "LocalRole",
    ] {
        let source = if matches!(name, "MoveRule" | "LocalRole") { &ownership } else { &typing };
        let body = source.split_once(&format!("{name} {{"))
            .and_then(|(_, rest)| rest.split_once('}'))
            .ok_or_else(|| Error::other(format!("missing checker enum {name}")))?.0;
        let cases = body.split_whitespace().collect::<Vec<_>>().join(", ");
        if name == "OperandKind" { definitions.push_str("#[cfg(not(bootstrap))] "); }
        definitions.push_str(&format!(
            "#[repr(u8)] #[derive(Clone, Copy, PartialEq, Debug)] pub(super) enum {name} {{ {cases} }}\n"
        ));
        if name.ends_with("Rule") {
            let variants = body.split_whitespace().map(|case| format!("Self::{case}"))
                .collect::<Vec<_>>().join(", ");
            definitions.push_str(&format!(
                "#[cfg(not(bootstrap))] impl {name} {{ pub(super) fn decode(tag: u8) -> Self {{ [{variants}][usize::from(tag)] }} }}\n"
            ));
        }
    }
    write(out.join("typing.rs"), definitions)
}

fn main() -> Result<()> {
    println!("cargo:rustc-check-cfg=cfg(bootstrap)");
    for name in ["HILEN_BOOTSTRAP", "HILEN_COMPILER", "PATH"] {
        println!("cargo:rerun-if-env-changed={name}");
    }
    let out = PathBuf::from(var("OUT_DIR").map_err(Error::other)?);
    println!("cargo:rerun-if-changed=compiler/typing.hl");
    println!("cargo:rerun-if-changed=compiler/ownership.hl");
    typing_rules(&out)?;
    if var_os("HILEN_BOOTSTRAP").is_some() {
        println!("cargo:rustc-cfg=bootstrap");
        return Ok(());
    }
    let bridges = [
        "src/lexer/bridge.c", "src/parser/bridge.c", "src/check/bridge.c",
        "src/check/fold.c", "src/check/literal.c", "src/check/ownership_bridge.c",
        "src/link/bridge.c",
    ];
    for path in ["compiler", "std"].into_iter().chain(bridges) {
        println!("cargo:rerun-if-changed={path}");
    }
    let hl = compiler(&out)?;
    let project = out.join("compiler");
    create_dir_all(out.join("std"))?;
    for file in ["std/json.hl", "std/functions.hl"] {
        copy(file, out.join(file))?;
    }
    create_dir_all(&project)?;
    let sources = Path::new("compiler");
    for entry in read_dir(&project)? {
        let entry = entry?;
        if entry.path().extension().is_some_and(|ext| ext == "hl")
            && !sources.join(entry.file_name()).try_exists()?
        {
            remove_file(entry.path())?;
        }
    }
    for entry in read_dir(sources)? {
        let entry = entry?;
        if entry.file_name() == "hilen.toml" || entry.path().extension().is_some_and(|ext| ext == "hl") {
            copy(entry.path(), project.join(entry.file_name()))?;
        }
    }
    let status = Command::new(&hl).arg("-O2").arg(&project).status()?;
    if !status.success() {
        return Err(Error::other(format!("{} failed to build the compiler library", hl.display())));
    }
    token_kinds(&out)?;
    let mut library = Build::new();
    if var("CARGO_CFG_TARGET_OS").as_deref() == Ok("macos") {
        let target = Command::new(var_os("RUSTC").ok_or_else(|| Error::other("missing rustc"))?)
            .args(["--print", "deployment-target", "--target"])
            .arg(var_os("TARGET").ok_or_else(|| Error::other("missing target"))?)
            .output()?;
        if !target.status.success() {
            return Err(Error::other(String::from_utf8_lossy(&target.stderr).to_string()));
        }
        let version = String::from_utf8(target.stdout).map_err(Error::other)?;
        if let Some(minimum) = version.trim().strip_prefix("MACOSX_DEPLOYMENT_TARGET=") {
            library.flag(format!("-mmacosx-version-min={minimum}"));
        }
    }
    let generated = project.join("target/.c/compiler");
    library.std("c23").opt_level(2).include(&generated).files(bridges);
    for name in ["syntax.c", "expressions.c", "blocks.c", "typing.c", "layout.c"] {
        library.file(generated.join(name));
    }
    for name in [
        "array", "callbacks", "dictionary", "file", "function", "heap", "memory",
        "number", "print", "shortest", "system", "test", "text",
    ] {
        library.file(format!("std/{name}.c"));
    }
    library.compile("hilen_frontend");
    Ok(())
}
