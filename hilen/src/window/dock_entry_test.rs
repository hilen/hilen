use std::{
    env::temp_dir,
    fs::{create_dir_all, remove_dir_all, write},
    path::Path,
    process,
};

use super::{
    entry, exec_value, icon_name, installed_entry, is_icon_of, is_own, remove_old_icons, write_changed,
};

#[test]
fn the_entry_names_the_icon_and_the_window_class() {
    assert_eq!(
        entry(
            "banda",
            "/home/me/banda",
            Path::new("/home/me/.config/banda/banda.png")
        ),
        "[Desktop Entry]\nType=Application\nName=banda\nExec=\"/home/me/banda\"\nIcon=/home/me/.config/banda/banda.png\nStartupWMClass=banda\nNoDisplay=true\nX-Hilen-Icon=true\n"
    );
}

#[test]
fn the_reserved_characters_of_exec_are_escaped() {
    assert_eq!(
        exec_value("/a b/$c\"d`e\\f%g"),
        "\"/a b/\\\\$c\\\\\"d\\\\`e\\\\\\\\f%%g\""
    );
}

/// The engine must never write over an entry the user made by hand.
#[test]
fn only_an_entry_with_the_mark_is_the_engines() {
    let ours = entry("x", "/x", Path::new("/x.png"));
    assert!(is_own(&ours));
    assert!(is_own(&ours.replace('\n', "\r\n")));
    assert!(!is_own("[Desktop Entry]\nType=Application\nName=x\nExec=/x\n"));
}

/// An installed package entry is found, so the engine does not hide it
/// behind an entry of the user.
#[test]
fn an_installed_entry_is_found_in_the_data_dirs() {
    let root = temp_dir().join(format!("hilen-dock-entry-{}", process::id()));
    let applications = root.join("b").join("applications");
    create_dir_all(&applications).unwrap();
    write(applications.join("banda.desktop"), "[Desktop Entry]\n").unwrap();
    let dirs = format!("{}::{}", root.join("a").display(), root.join("b").display());
    assert_eq!(
        installed_entry("banda", &dirs),
        Some(applications.join("banda.desktop"))
    );
    assert_eq!(installed_entry("term", &dirs), None);
    remove_dir_all(&root).unwrap();
}

#[test]
fn a_file_is_written_only_when_it_changed() {
    let root = temp_dir().join(format!("hilen-dock-write-{}", process::id()));
    let path = root.join("folder").join("banda.png");
    assert!(write_changed(&path, b"one").unwrap());
    assert!(!write_changed(&path, b"one").unwrap());
    assert!(write_changed(&path, b"two").unwrap());
    remove_dir_all(&root).unwrap();
}

/// GNOME caches an icon file by its path, a new icon must get a new name.
#[test]
fn the_icon_name_changes_with_the_icon() {
    let one = icon_name("banda", b"one");
    assert_eq!(one, icon_name("banda", b"one"));
    assert_ne!(one, icon_name("banda", b"two"));
    assert!(is_icon_of(&one, "banda"));
    assert!(!is_icon_of(&one, "band"));
    assert!(!is_icon_of("banda.png", "banda"));
    assert!(!is_icon_of("banda-notes.png", "banda"));
}

/// Only the old icons of this app go, the files of the user and the icons of
/// another app of the project stay.
#[test]
fn old_icons_of_the_app_are_removed() {
    let root = temp_dir().join(format!("hilen-dock-icons-{}", process::id()));
    create_dir_all(&root).unwrap();
    let current = root.join(icon_name("banda", b"new"));
    let old = root.join(icon_name("banda", b"old"));
    let other = root.join(icon_name("banda-daemon", b"old"));
    let user = root.join("banda-notes.png");
    for path in [&current, &old, &other, &user] {
        write(path, b"x").unwrap();
    }
    remove_old_icons(&root, "banda", &current).unwrap();
    assert!(current.exists());
    assert!(!old.exists());
    assert!(other.exists());
    assert!(user.exists());
    remove_dir_all(&root).unwrap();
}
