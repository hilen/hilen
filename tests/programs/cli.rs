use super::{error, freed};

#[test]
fn cli_defaults_work_in_literals_and_builders() {
    let source = r#"Settings {
    // Limit the number of items
    count: Named<I64> = 10
    host: Text = "local"
    active: Bool = true
}

main {
    settings = Settings { host: "other" }
    print(settings.count)
    print(settings.host)
    print(settings.active)
    Settings.type {
        Struct(info) {
            print(info.fields[0].description)
            print(info.fields[0].default)
            draft = info.builder
            draft.set(info.fields[0], 5)
            print(draft.build?)
        }
        _ {}
    }
}
"#;
    assert_eq!(
        freed(source),
        "10\nother\ntrue\nLimit the number of items\n10\nSettings { count: 5 host: \"local\" active: true }\n"
    );
    assert!(error("Bad { amount: I64 = \"no\" }\nmain {}\n").contains("Text"));
}

#[test]
fn cli_parses_flags_options_and_positionals() {
    let source = r#"Args {
    repo: Text
    folder: Text?
    recursive: Flag
    depth: Named<I64> = 10
    extra: [Text]
}

main {
    options: Args = cli_parse("clone", ["repo" "-r" "--depth" "5" "dir" "a" "b"])?
    print(options)
}
"#;
    assert_eq!(
        freed(source),
        "Args { repo: \"repo\" folder: Some(\"dir\") recursive: true depth: 5 extra: [\"a\" \"b\"] }\n"
    );
}

fn script(source: &str, words: &[&str]) -> (i32, String, String) {
    let dir = super::folder(&[("tool.hl", &format!("#!/usr/bin/env hl\n\n{source}"))]);
    let mut args = vec!["tool.hl"];
    args.extend_from_slice(words);
    let output = super::hilen(&dir, &args);
    (
        output.status.code().unwrap(),
        String::from_utf8(output.stdout).unwrap(),
        String::from_utf8(output.stderr).unwrap(),
    )
}

const OPTIONS: &str = r#"Args {
    // Repository to clone
    repo: Text
    folder: Text?
    // Clone submodules
    recursive: Flag
    // Limit commit history
    depth: Named<I64> = 10
}

main {
    options: Args = cli()?
    print(options)
}
"#;

#[test]
fn cli_uses_process_arguments_and_the_script_name() {
    let (code, out, err) = script(OPTIONS, &["owner/repo", "-r"]);
    assert_eq!(code, 0, "{err}");
    assert_eq!(
        out,
        "Args { repo: \"owner/repo\" folder: None recursive: true depth: 10 }\n"
    );
    let (code, out, err) = script(OPTIONS, &["--help"]);
    assert_eq!(code, 0, "{err}");
    assert!(
        out.starts_with("Usage: tool <repo> [folder] [options]"),
        "{out}"
    );
    assert!(out.contains("repo  Repository to clone"), "{out}");
    assert!(out.contains("-r, --recursive  Clone submodules"), "{out}");
    assert!(
        out.contains("-d, --depth <I64>  Limit commit history [default: 10]"),
        "{out}"
    );
    assert!(out.contains("-h, --help"), "{out}");
}

#[test]
fn cli_maps_subcommands_to_enum_cases() {
    let source = r#"Command {
    Build
    Flash(Text)
    TestRun(I64 Text?)
}

main {
    command: Command = cli()?
    print(command)
}
"#;
    let (code, out, err) = script(source, &["flash", "disk2"]);
    assert_eq!(code, 0, "{err}");
    assert_eq!(out, "Flash(\"disk2\")\n");
    let (code, out, err) = script(source, &["test-run", "-2"]);
    assert_eq!(code, 0, "{err}");
    assert_eq!(out, "TestRun(-2 None)\n");
}

#[test]
fn cli_reserves_help_and_disables_colliding_short_flags() {
    let source = r#"Args {
    debug: Flag
    dry_run: Flag
    host: Named<Text?>
    ports: Named<[I64]>
}

main {
    options: Args = cli()?
    print(options)
}
"#;
    let (code, out, err) = script(source, &["-h"]);
    assert_eq!(code, 0, "{err}");
    assert!(out.contains("--dry-run") && !out.contains("-d,"), "{out}");
    assert!(out.contains("--host <Text>") && !out.contains("-h, --host"));
    let (code, out, err) = script(source, &["--dry-run", "--ports=3", "-p", "4", "--host=a=b"]);
    assert_eq!(code, 0, "{err}");
    assert_eq!(
        out,
        "Args { debug: false dry_run: true host: Some(\"a=b\") ports: [3 4] }\n"
    );
    let (code, _, err) = script(source, &["-d"]);
    assert_eq!(code, 1);
    assert!(err.contains("unknown option -d"), "{err}");
}

#[test]
fn cli_checks_required_arguments_and_values() {
    let source = r#"Args {
    level: I64 = 4
    path: Text
    port: Named<U8>
    tags: [Text]
}

main {
    print(cli_parse<Args>("pack", ["--port" "9" "docs" "--" "-h" "--port"])?)
    print(cli_parse<Args>("pack", ["2" "docs" "-p" "8"])?)
    print(cli_parse<Args>("pack", ["--port" "256" "docs"]))
    print(cli_parse<Args>("pack", ["--port"]))
    print(cli_parse<Args>("pack", ["docs"]))
    print(cli_parse<Args>("pack", ["-p" "2" "--port=5" "docs"]))
}
"#;
    let out = freed(source);
    let lines: Vec<_> = out.lines().collect();
    assert_eq!(
        lines[0],
        "Args { level: 4 path: \"docs\" port: 9 tags: [\"-h\" \"--port\"] }"
    );
    assert_eq!(
        lines[1],
        "Args { level: 2 path: \"docs\" port: 8 tags: [] }"
    );
    for reason in [
        "expected U8 for port",
        "missing value",
        "missing option",
        "duplicate option",
    ] {
        assert!(out.contains(reason), "{out}");
    }
}

#[test]
fn cli_accepts_an_empty_argument_struct() {
    let source = "Args {}\nmain {\n    cli<Args>()?\n    print(1)\n}\n";
    assert_eq!(script(source, &[]), (0, "1\n".to_string(), String::new()));
    let (code, _, err) = script(source, &["extra"]);
    assert_eq!(code, 1);
    assert!(err.contains("unexpected argument extra"), "{err}");
}

#[test]
fn cli_subcommands_take_a_struct_with_its_own_options() {
    let source = r#"Upload {
    path: Text
    dry_run: Flag
}

Command {
    List
    Send(Upload)
}

main {
    command: Command = cli()?
    print(command)
}
"#;
    let (code, out, err) = script(source, &["send", "-d", "file"]);
    assert_eq!(code, 0, "{err}");
    assert_eq!(out, "Send(Upload { path: \"file\" dry_run: true })\n");
    let (code, out, err) = script(source, &["send", "--help"]);
    assert_eq!(code, 0, "{err}");
    assert!(
        out.contains("Usage: tool send <path>") && out.contains("-d, --dry-run"),
        "{out}"
    );
}

#[test]
fn cli_defaults_survive_explicit_code() {
    let dir = super::folder(&[("tool.hl", OPTIONS)]);
    let output = super::hilen(&dir, &["explicit", "tool.hl"]);
    assert!(output.status.success(), "{output:?}");
    let source = String::from_utf8(output.stdout).unwrap();
    assert!(source.contains("depth: Named<I64> = 10"), "{source}");
    assert!(source.contains("recursive: Flag"), "{source}");
    let (code, out, err) = script(&source, &["repo"]);
    assert_eq!(code, 0, "{err}");
    assert!(out.contains("recursive: false depth: 10"), "{out}");
}

#[test]
fn cli_defaults_work_for_inherited_and_template_fields() {
    let source = r#"DEFAULT_COUNT = 5

Config {
    count: I64 = DEFAULT_COUNT * 2
}

Local: Config {
    path: Text = "."
}

Item<T> {
    value: T
    count: I64 = 3
}

main {
    print(Local {})
    print(Item { value: "hi" })
    print(cli_parse<Local>("local", []))
    print(from_json<Local>("\{}"))
}
"#;
    let out = freed(source);
    assert_eq!(
        out,
        "Local { count: 10 path: \".\" }\nItem { value: \"hi\" count: 3 }\nOk(Local { count: 10 path: \".\" })\nOk(Local { count: 10 path: \".\" })\n"
    );
}

#[test]
fn cli_rejects_reserved_help_and_misplaced_lists() {
    let source = r#"Reserved { help: Flag }
WrongOrder { names: [Text] path: Text }

main {
    print(cli_parse<Reserved>("test", []))
    print(cli_parse<WrongOrder>("test", []))
}
"#;
    assert_eq!(
        freed(source),
        "Err(\"--help is reserved\")\nErr(\"a list must be the last positional argument\")\n"
    );
}

#[test]
fn cli_direct_field_uses_the_explicit_type() {
    let source = r#"Args { repo: Text }
Other { name: Text }

main {
    repo = cli<Args>()?.repo
    print(repo)
    options: Other = cli()?
    print(options.name)
    print(cli<Other>()?.name)
}
"#;
    let (code, out, err) = script(source, &["owner/repo"]);
    assert_eq!(code, 0, "{err}");
    assert_eq!(out, "owner/repo\n".repeat(3));
}

#[test]
fn cli_direct_field_requires_a_type_even_with_args_in_scope() {
    let source = "Args { repo: Text }\n\nmain {\n    repo = cli()?.repo\n    print(repo)\n}\n";
    assert!(error(source).contains("nothing here says what `T` of `cli` is"));
}
