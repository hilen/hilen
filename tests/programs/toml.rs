use super::{folder, run_in};

#[test]
fn manifests_round_trip_and_errors_keep_their_position() {
    let source = r#"Package { name: Text }
Profile { opt_level: I64 lto: Bool flags: [Text] debug: Bool? }
Manifest { package: Package profile: [Text: Profile] dependencies: [Text: [Text: Text]] }

check(data: Text) -> Result {
    parsed: Manifest = from_toml(data)?
    print(parsed.package.name)
    print(parsed.profile["release"].debug)
    print(parsed.profile["release"].opt_level)
    print(parsed.dependencies["gm"]["path"])
    first: Manifest = from_toml(toml(parsed))?
    second: Manifest = from_toml(pretty_toml(parsed))?
    print(json(first) == json(parsed))
    print(json(second) == json(parsed))
    Ok
}

main {
    print(check(embed_text("sample.toml")))
    print(from_toml<Package>("name = 'a'\nname = 'b'"))
    print(from_toml<Package>("name = 1"))
}"#;
    let manifest = r#"[package]
name = "demo" # package name

[dependencies]
gm = { path = '../gm' }

[profile.release]
opt-level = 3
lto = true
flags = ["-O3", "-g",]
"#;
    let dir = folder(&[("main.hl", source), ("sample.toml", manifest)]);
    let output = run_in(&dir, "main.hl");
    assert!(
        output.starts_with("demo\nNone\n3\n../gm\ntrue\ntrue\nOk\n"),
        "{output}"
    );
    assert!(output.contains("2:1: duplicate key name"), "{output}");
    assert!(output.contains("1:8: expected Text"), "{output}");
}
