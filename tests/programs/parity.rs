use std::{
    io::Write,
    path::Path,
    process::{Command, Output, Stdio},
    thread::current,
};

use super::{compiler_path, folder};

fn evaluate(compiler: &Path, mode: &str, source: &str) -> Output {
    let dir = folder(&[("case.hl", source)]);
    let root = dir.path();
    let mut command = Command::new(compiler);
    command.current_dir(root).env("XDG_CACHE_HOME", root.join("cache"));
    if mode == "fmt" {
        let mut child = command
            .arg(mode)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        child.stdin.take().unwrap().write_all(source.as_bytes()).unwrap();
        return child.wait_with_output().unwrap();
    }
    if mode == "explicit" {
        return command.args([mode, "case.hl"]).output().unwrap();
    }
    let built = command.arg("case.hl").output().unwrap();
    if !built.status.success() || mode == "reject" {
        return built;
    }
    Command::new(root.join("target/case")).current_dir(root).output().unwrap()
}

pub(super) fn compare(reference: &Path, standalone: &Path) {
    let cases = [
        ("type reflection", "run", "main { print(F64.type) }\n"),
        ("status", "run", "main -> U8 { print(42)\n 17 }\n"),
        ("task", "run", "async twice I64 = 2 * a\nasync main { x = spawn twice(6)\n print(x.await) }\n"),
        ("borrow", "run", "main { xs = [1 2 3]\n print(xs.slice(0, 1)) }\n"),
        ("missing name", "reject", "main {\n    print(missing)\n}\n"),
        ("missing operand", "reject", "main {\n    print(1 +)\n}\n"),
        ("wrong arity", "reject", "add I64 = a + 1\nmain { print(add(1, 2)) }\n"),
        ("formatter", "fmt", "main{\nprint(2+3) // result\n}\n"),
        ("explicit", "explicit", "twice I64 = a * 2\n\nmain {\n    print(twice(3))\n}\n"),
    ];
    println!("reference {}", reference.display());
    println!("standalone {}", standalone.display());
    let mut differences = Vec::new();
    for (name, mode, source) in cases {
        let expected = evaluate(reference, mode, source);
        let actual = evaluate(standalone, mode, source);
        assert!(expected.status.code().is_some(), "{name}: {expected:?}");
        if mode == "reject" {
            assert!(!expected.status.success(), "{name}");
        } else if name != "status" {
            assert!(expected.status.success(), "{name}: {expected:?}");
        }
        if actual.status != expected.status || actual.stdout != expected.stdout || actual.stderr != expected.stderr {
            differences.push(format!("{name}\nreference {expected:?}\nstandalone {actual:?}"));
        }
    }
    assert!(differences.is_empty(), "{}", differences.join("\n"));
    println!("{} matching cases", cases.len());
}

pub(super) fn compare_build(source: &str, root: &Path, built: &Output, peer: &Path) {
    let compiler = compiler_path();
    assert_ne!(compiler.canonicalize().unwrap(), peer, "choose different compilers");
    let thread = current();
    let name = thread.name().unwrap_or("program");
    let dir = folder(&[("main.hl", source)]);
    let other = dir.path();
    let expected = Command::new(peer)
        .arg(other.join("main.hl"))
        .env("XDG_CACHE_HOME", other.join(".cache"))
        .output()
        .unwrap();
    let check = |stage: &str, a: &Output, b: &Output| {
        let normalize = |output: &Output, folder: &Path| {
            String::from_utf8_lossy(&output.stderr).replace(folder.to_str().unwrap(), "<project>")
        };
        assert!(
            a.status.code().is_some()
                && a.status == b.status
                && a.stdout == b.stdout
                && normalize(a, other) == normalize(b, root),
            "different {stage} for {name}\n{peer:?} {a:?}\n{compiler:?} {b:?}"
        );
    };
    check("build", &expected, built);
    if built.status.success() {
        let execute = |path: &Path| {
            Command::new(path.join("target/main")).current_dir(path).output().unwrap()
        };
        let a = execute(other);
        let b = execute(root);
        check("execution", &a, &b);
        println!("matching execution {name} {compiler:?} {peer:?} {b:?}");
    }
}
