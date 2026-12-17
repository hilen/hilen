use std::{
    env::var,
    fs::{Permissions, set_permissions, write},
    os::unix::fs::PermissionsExt,
    process::Command,
};

use crate::{compiler_path, folder, run_in};

#[test]
fn a_build_of_kept_objects_links_with_no_cc() {
    let first = "main {\n    print(2 ^ 3)\n}\n";
    let dir = folder(&[("one.hl", first), ("bin/cc", "#!/bin/sh\nexit 1\n")]);
    assert_eq!(run_in(&dir, "one.hl"), "8\n");
    write(
        dir.path().join("one.hl"),
        "main {\n    print(sqrt(16))\n}\n",
    )
    .unwrap();
    assert_eq!(run_in(&dir, "one.hl"), "4\n");
    // The first program is built again from its kept object, while a `cc`
    // that always fails stands first on the path.
    write(dir.path().join("one.hl"), first).unwrap();
    let bin = dir.path().join("bin");
    set_permissions(bin.join("cc"), Permissions::from_mode(0o755)).unwrap();
    let output = Command::new(compiler_path())
        .args(["run", "one.hl"])
        .current_dir(dir.path())
        .env("XDG_CACHE_HOME", dir.path().join(".cache"))
        .env(
            "PATH",
            format!("{}:{}", bin.display(), var("PATH").unwrap()),
        )
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{said}");
    assert!(said.starts_with("built in "), "{said}");
    assert_eq!(String::from_utf8_lossy(&output.stdout), "8\n");
}
