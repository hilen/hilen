//! The line of the linker. `cc` knows how this system links a program, and
//! with `-v` it prints the line it starts the linker with. The compiler
//! reads that line 1 time, keeps it, and starts the linker itself from
//! then on: the start of `cc` is most of the time of a link.

use std::{
    fs::read,
    io,
    mem::take,
    path::{Path, PathBuf},
    process::Command,
};

use serde::{Deserialize, Serialize};

use crate::cache::store;

/// A piece of the line.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Part {
    /// A word that is the same for every program.
    Word(String),
    /// The file the linker makes.
    Output,
    /// The object files of the program, in their order.
    Objects,
    /// The small list of C functions.
    List,
}

/// A line that links against a small list of C functions, in place of
/// the list of the whole system.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Small {
    pub line: Vec<Part>,
    /// The system the list is for, like `arm64-macos`.
    pub target: String,
}

/// What the compiler learned from `cc` about the link.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Learned {
    pub linker: String,
    pub line: Vec<Part>,
    pub small: Option<Small>,
    /// False when `cc` links and the linker started with this line does
    /// not. Every link goes through `cc` then.
    pub works: bool,
}

impl Learned {
    /// Nothing could be read from what `cc` printed.
    pub fn none() -> Self {
        Self {
            linker: String::new(),
            line: Vec::new(),
            small: None,
            works: false,
        }
    }

    /// The kept line. None when none is kept, or one of another form.
    pub fn read(path: &Path) -> Option<Self> {
        serde_json::from_slice(&read(path).ok()?).ok()
    }

    pub fn keep(&self, path: &Path) -> io::Result<()> {
        store(&serde_json::to_vec(self)?, path)
    }

    /// Both are the same line, whether it works or not.
    pub fn same_line(&self, other: &Self) -> bool {
        self.linker == other.linker && self.line == other.line && self.small == other.small
    }

    /// Links a program with the linker itself. False when the linker
    /// could not: the caller links through `cc` then, which also tells a
    /// mistake of the program. `flags` name the C libraries of the program,
    /// and `list` is the small list of C functions, tried first.
    pub fn link(
        &self,
        objects: &[PathBuf],
        flags: &[String],
        output: &Path,
        list: Option<&Path>,
    ) -> bool {
        if let (Some(small), Some(list)) = (&self.small, list)
            && self.run(&small.line, objects, flags, output, Some(list))
        {
            return true;
        }
        self.run(&self.line, objects, flags, output, None)
    }

    fn run(
        &self,
        line: &[Part],
        objects: &[PathBuf],
        flags: &[String],
        output: &Path,
        list: Option<&Path>,
    ) -> bool {
        let mut command = Command::new(&self.linker);
        for part in line {
            match part {
                Part::Word(word) => command.arg(word),
                Part::Output => command.arg(output),
                Part::Objects => command.args(objects).args(flags),
                Part::List => match list {
                    Some(list) => command.arg(list),
                    None => return false,
                },
            };
        }
        command.output().is_ok_and(|result| result.status.success())
    }
}

/// Reads the line of the linker out of what `cc -v` printed for a link of
/// `objects` into `output`. `flags` name the C libraries of that program,
/// which the line leaves out. `mac` says the line is the one of the linker
/// of Apple. On other systems `linker` is the linker `cc` names. None when
/// the line is not there or does not read.
pub fn learn(
    said: &str,
    objects: &[String],
    flags: &[String],
    output: &str,
    mac: bool,
    linker: Option<String>,
) -> Option<Learned> {
    let first = objects.first()?;
    // The line of the linker is the one that names the object files.
    let words = said
        .lines()
        .rev()
        .map(split)
        .find(|words| words.contains(first))?;
    if mac {
        mac_line(&words)
    } else {
        plain_line(&words, objects, flags, output, linker?)
    }
}

/// The words of a line as a shell reads them. `cc` puts a word with a
/// space in it between `"`.
fn split(line: &str) -> Vec<String> {
    let mut words = Vec::new();
    let mut word = String::new();
    let mut open = false;
    let mut quoted = false;
    let mut chars = line.chars();
    while let Some(c) = chars.next() {
        match c {
            '"' => {
                quoted = !quoted;
                open = true;
            }
            '\\' if quoted => {
                if let Some(next) = chars.next() {
                    word.push(next);
                }
            }
            c if c.is_whitespace() && !quoted => {
                if open {
                    words.push(take(&mut word));
                    open = false;
                }
            }
            c => {
                word.push(c);
                open = true;
            }
        }
    }
    if open {
        words.push(word);
    }
    words
}

/// The words behind a flag of the line, `count` of them.
fn behind<'a>(words: &'a [String], flag: &str, count: usize) -> Option<&'a [String]> {
    let at = words.iter().position(|word| word == flag)?;
    words.get(at + 1..at + 1 + count)
}

fn word(text: &str) -> Part {
    Part::Word(text.to_string())
}

/// The line for the linker of Apple. Only what a Math program needs of
/// the line of `cc` stays: the CPU, the versions of the system, and where
/// the list of the functions of the system is.
fn mac_line(words: &[String]) -> Option<Learned> {
    let linker = words.first()?.clone();
    let [arch] = behind(words, "-arch", 1)? else {
        return None;
    };
    let [platform, least, sdk] = behind(words, "-platform_version", 3)? else {
        return None;
    };
    let [root] = behind(words, "-syslibroot", 1)? else {
        return None;
    };
    let head = [
        "-arch",
        arch.as_str(),
        "-platform_version",
        platform.as_str(),
        least.as_str(),
        sdk.as_str(),
        "-o",
    ];
    let mut head: Vec<Part> = head.into_iter().map(word).collect();
    head.extend([Part::Output, Part::Objects]);
    let mut line = head.clone();
    line.extend([word("-syslibroot"), word(root), word("-lSystem")]);
    head.push(Part::List);
    Some(Learned {
        linker,
        line,
        small: Some(Small {
            line: head,
            target: format!("{arch}-{platform}"),
        }),
        works: true,
    })
}

/// The line of `cc` as it is, with the places of the object files and of
/// the output marked. The plugin of `cc` for its own object files is left
/// out: it names a temp file of the `cc` run that printed the line.
fn plain_line(
    words: &[String],
    objects: &[String],
    flags: &[String],
    output: &str,
    linker: String,
) -> Option<Learned> {
    let mut line = Vec::new();
    let mut placed = false;
    let mut made = false;
    let mut rest = words.iter().skip(1);
    while let Some(text) = rest.next() {
        match text.as_str() {
            "-plugin" => {
                rest.next()?;
            }
            "-o" => {
                if rest.next()? != output {
                    return None;
                }
                line.extend([word("-o"), Part::Output]);
                made = true;
            }
            option if option.starts_with("-plugin-opt=") => {}
            _ if flags.contains(text) => {}
            _ if objects.contains(text) => {
                if !placed {
                    line.push(Part::Objects);
                    placed = true;
                }
            }
            _ => line.push(word(text)),
        }
    }
    (placed && made).then_some(Learned {
        linker,
        line,
        small: None,
        works: true,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn texts(words: &[&str]) -> Vec<String> {
        words.iter().map(ToString::to_string).collect()
    }

    /// A line as a person reads it: `<out>` for the output, `<objects>`
    /// for the object files and `<list>` for the small list.
    fn shown(line: &[Part]) -> String {
        let words: Vec<&str> = line
            .iter()
            .map(|part| match part {
                Part::Word(word) => word.as_str(),
                Part::Output => "<out>",
                Part::Objects => "<objects>",
                Part::List => "<list>",
            })
            .collect();
        words.join(" ")
    }

    #[test]
    fn words_split_like_in_a_shell() {
        let words = split(r#" "/a b/ld" -o out  "x\"y" plain"#);
        assert_eq!(words, ["/a b/ld", "-o", "out", "x\"y", "plain"]);
        assert!(split("   ").is_empty());
    }

    #[test]
    fn the_line_of_a_mac_keeps_only_what_a_math_program_needs() {
        let said = r#"Apple clang version 17.0.0 (clang-1700.6.4.2)
Target: arm64-apple-darwin24.6.0
 "/Xcode beta.app/usr/bin/ld" -demangle -lto_library /X/usr/lib/libLTO.dylib -dynamic -arch arm64 -platform_version macos 15.0.0 26.2 -syslibroot "/Xcode beta.app/MacOSX.sdk" -mllvm -enable-linkonceodr-outlining -o /t/out -L/usr/local/lib /t/program.o /c/geo.o /c/runtime.o -lm -lSystem /X/lib/darwin/libclang_rt.osx.a
"#;
        let objects = texts(&["/t/program.o", "/c/geo.o", "/c/runtime.o"]);
        let learned = learn(said, &objects, &[], "/t/out", true, None).unwrap();
        assert_eq!(learned.linker, "/Xcode beta.app/usr/bin/ld");
        assert!(learned.works);
        assert_eq!(
            shown(&learned.line),
            "-arch arm64 -platform_version macos 15.0.0 26.2 -o <out> <objects> -syslibroot /Xcode beta.app/MacOSX.sdk -lSystem"
        );
        let small = learned.small.unwrap();
        assert_eq!(small.target, "arm64-macos");
        assert_eq!(
            shown(&small.line),
            "-arch arm64 -platform_version macos 15.0.0 26.2 -o <out> <objects> <list>"
        );
    }

    #[test]
    fn a_line_leaves_out_the_c_libraries_of_the_program_it_was_read_from() {
        let said =
            " /nix/gcc/libexec/collect2 -o /t/out /t/program.o /c/runtime.o -lsqlite3 -lm -lc\n";
        let objects = texts(&["/t/program.o", "/c/runtime.o"]);
        let flags = texts(&["-lsqlite3"]);
        let linker = Some("/nix/bin/ld".to_string());
        let learned = learn(said, &objects, &flags, "/t/out", false, linker).unwrap();
        assert_eq!(shown(&learned.line), "-o <out> <objects> -lm -lc");
    }

    #[test]
    fn the_line_of_another_system_stays_with_its_places_marked() {
        let said = "Using built-in specs.
COLLECT_GCC=/nix/gcc/bin/gcc
 /nix/gcc/libexec/collect2 -plugin /nix/gcc/liblto_plugin.so -plugin-opt=/nix/gcc/lto-wrapper -plugin-opt=-fresolution=/tmp/cc1.res --eh-frame-hdr -m elf_x86_64 -dynamic-linker /nix/glibc/ld-linux-x86-64.so.2 -pie -o /t/out /nix/glibc/Scrt1.o -L/nix/glibc/lib /t/program.o /c/std.o /c/runtime.o -lm -lgcc -lc /nix/glibc/crtn.o
";
        let objects = texts(&["/t/program.o", "/c/std.o", "/c/runtime.o"]);
        let linker = Some("/nix/bin/ld".to_string());
        let learned = learn(said, &objects, &[], "/t/out", false, linker.clone()).unwrap();
        assert_eq!(learned.linker, "/nix/bin/ld");
        assert_eq!(learned.small, None);
        assert_eq!(
            shown(&learned.line),
            "--eh-frame-hdr -m elf_x86_64 -dynamic-linker /nix/glibc/ld-linux-x86-64.so.2 -pie -o <out> /nix/glibc/Scrt1.o -L/nix/glibc/lib <objects> -lm -lgcc -lc /nix/glibc/crtn.o"
        );
        // With no linker named, or another output than the one asked for,
        // there is no line.
        assert_eq!(learn(said, &objects, &[], "/t/out", false, None), None);
        assert_eq!(learn(said, &objects, &[], "/t/other", false, linker), None);
    }

    #[test]
    fn a_text_with_no_linker_line_gives_none() {
        let objects = texts(&["/t/program.o"]);
        assert_eq!(
            learn(
                "cc: error: no such file",
                &objects,
                &[],
                "/t/out",
                true,
                None
            ),
            None
        );
        assert_eq!(
            learn("", &objects, &[], "/t/out", false, Some("ld".to_string())),
            None
        );
        // The line of a mac with no SDK named.
        let said = r#" "/ld" -arch arm64 -o /t/out /t/program.o -lSystem"#;
        assert_eq!(learn(said, &objects, &[], "/t/out", true, None), None);
    }

    #[test]
    fn the_same_line_is_known_also_when_it_does_not_work() {
        let said = r#" "/ld" -arch arm64 -platform_version macos 15.0 26.2 -syslibroot /sdk -o /t/out /t/program.o"#;
        let objects = texts(&["/t/program.o"]);
        let learned = learn(said, &objects, &[], "/t/out", true, None).unwrap();
        let broken = Learned {
            works: false,
            ..learned.clone()
        };
        assert!(learned.same_line(&broken));
        assert!(!learned.same_line(&Learned::none()));
    }
}
