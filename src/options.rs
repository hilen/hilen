//! The options of a build: how `cc` optimizes, whether it writes debug info
//! and links with LTO, and any other flags it gets. A profile of the project
//! file sets them, and the flags of the command win over the profile. The
//! flags have the names `cc` gives them, and math turns each one into the
//! flag of the C compiler of the system, clang or gcc.

use std::{process::Command, sync::OnceLock};

use serde::Deserialize;

/// The flag of the command that picks the profile `release`.
pub const RELEASE: &str = "--release";
/// The C every C file of a build is.
pub const C_STANDARD: &str = "-std=c23";

/// How much `cc` optimizes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Level {
    Zero,
    One,
    Two,
    Three,
    /// For a small program.
    Size,
}

impl Level {
    fn flag(self) -> &'static str {
        match self {
            Self::Zero => "-O0",
            Self::One => "-O1",
            Self::Two => "-O2",
            Self::Three => "-O3",
            Self::Size => "-Os",
        }
    }

    fn of_flag(flag: &str) -> Option<Self> {
        Some(match flag {
            "-O0" => Self::Zero,
            "-O1" => Self::One,
            "-O2" => Self::Two,
            "-O3" => Self::Three,
            "-Os" => Self::Size,
            _ => return None,
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Options {
    pub level: Level,
    pub debug: bool,
    pub lto: bool,
    /// The other flags of `cc`, as written.
    pub flags: Vec<String>,
}

/// The C compiler of the system, which writes some flags its own way.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Compiler {
    Clang,
    Gcc,
}

impl Compiler {
    /// The compiler `cc` is, by what `cc --version` prints. A `cc` that
    /// does not answer is taken as gcc, the build then tells the error of
    /// `cc` itself.
    pub fn of_system() -> Self {
        static FOUND: OnceLock<Compiler> = OnceLock::new();
        *FOUND.get_or_init(|| {
            let said = Command::new("cc").arg("--version").output();
            match said {
                Ok(said) if String::from_utf8_lossy(&said.stdout).contains("clang") => Self::Clang,
                _ => Self::Gcc,
            }
        })
    }

    fn lto(self) -> &'static str {
        match self {
            // ThinLTO works on several cores while it links.
            Self::Clang => "-flto=thin",
            Self::Gcc => "-flto=auto",
        }
    }
}

impl Options {
    /// The profile `debug` of a project file that sets none of it.
    pub fn debug() -> Self {
        Self {
            level: Level::Zero,
            debug: true,
            lto: false,
            flags: Vec::new(),
        }
    }

    /// The profile `release` of a project file that sets none of it.
    pub fn release() -> Self {
        Self {
            level: Level::Three,
            debug: false,
            lto: true,
            flags: Vec::new(),
        }
    }

    /// Takes a flag of the command, written the way `cc` writes it, like
    /// `-O2`, `-g`, `-g0`, `-flto` or `-fno-lto`. Any other word that starts
    /// with `-` goes to `cc` as it is. Gives false for a word that is no
    /// flag.
    pub fn take(&mut self, flag: &str) -> bool {
        if let Some(level) = Level::of_flag(flag) {
            self.level = level;
            return true;
        }
        match flag {
            "-g" => self.debug = true,
            "-g0" => self.debug = false,
            "-flto" => self.lto = true,
            "-fno-lto" => self.lto = false,
            other if other.starts_with('-') && other.len() > 1 && other != RELEASE => {
                self.flags.push(other.to_string());
            }
            _ => return false,
        }
        true
    }

    /// The flags `cc` compiles a C file with. Only the flag of LTO asks
    /// which compiler `cc` is, so a build with no LTO and nothing to
    /// compile needs no `cc`.
    pub fn compile_flags(&self) -> Vec<String> {
        self.flags_for(self.lto.then(Compiler::of_system))
    }

    fn flags_for(&self, lto: Option<Compiler>) -> Vec<String> {
        let mut flags = vec![C_STANDARD.to_string(), self.level.flag().to_string()];
        if self.debug {
            flags.push("-g".to_string());
        }
        if let Some(compiler) = lto {
            flags.push(compiler.lto().to_string());
        }
        flags.extend(self.flags.iter().cloned());
        flags
    }

    /// The flags of the link. With LTO the optimizer runs again there, so
    /// it needs the level and the other flags too.
    pub fn link_flags(&self) -> Vec<String> {
        if self.lto {
            self.compile_flags()
        } else {
            self.flags.clone()
        }
    }

    /// A text that names these options, for the names things are kept
    /// under.
    pub fn name(&self) -> String {
        self.compile_flags().join(" ")
    }
}

/// What the words of a command ask of a build: the profile `release` or
/// `debug`, and flags that win over it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Wanted {
    pub release: bool,
    pub flags: Vec<String>,
}

impl Wanted {
    /// Takes a word of the command. Gives false for a word that is no flag
    /// of a build.
    pub fn take(&mut self, word: &str) -> bool {
        if word == RELEASE {
            self.release = true;
            return true;
        }
        if Options::debug().take(word) {
            self.flags.push(word.to_string());
            return true;
        }
        false
    }

    /// The options of a build of a project with these profiles.
    pub fn options(&self, profiles: &Profiles) -> Result<Options, String> {
        let mut options = profiles.options(self.release)?;
        for flag in &self.flags {
            options.take(flag);
        }
        Ok(options)
    }
}

/// The profiles of a project file, `[profile.debug]` and
/// `[profile.release]`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Profiles {
    pub debug: Option<Profile>,
    pub release: Option<Profile>,
}

/// A profile of a project file. What it does not set comes from the
/// default profile of its name.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "kebab-case")]
pub struct Profile {
    opt_level: Option<OptLevel>,
    debug: Option<bool>,
    lto: Option<bool>,
    flags: Option<Vec<String>>,
}

/// `opt-level = 2` or `opt-level = "s"`.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(untagged)]
enum OptLevel {
    Number(u8),
    Text(String),
}

impl Profiles {
    /// The options of a build: the profile `release` with `release`, else
    /// `debug`, over its default.
    pub fn options(&self, release: bool) -> Result<Options, String> {
        let (profile, base) = if release {
            (&self.release, Options::release())
        } else {
            (&self.debug, Options::debug())
        };
        match profile {
            Some(profile) => profile.over(base),
            None => Ok(base),
        }
    }
}

impl Profile {
    fn over(&self, mut options: Options) -> Result<Options, String> {
        if let Some(level) = &self.opt_level {
            let flag = match level {
                OptLevel::Number(number) => format!("-O{number}"),
                OptLevel::Text(text) => format!("-O{text}"),
            };
            options.level = Level::of_flag(&flag)
                .ok_or_else(|| "`opt-level` is 0, 1, 2, 3 or \"s\"".to_string())?;
        }
        if let Some(debug) = self.debug {
            options.debug = debug;
        }
        if let Some(lto) = self.lto {
            options.lto = lto;
        }
        if let Some(flags) = &self.flags {
            options.flags.clone_from(flags);
        }
        Ok(options)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_flags_of_the_command_win_over_the_profile() {
        let profiles: Profiles = toml::from_str(
            "[release]\nopt-level = \"s\"\nflags = [\"-mcpu=native\"]\n[debug]\nopt-level = 1\n",
        )
        .unwrap();
        let mut release = profiles.options(true).unwrap();
        assert_eq!(release.level, Level::Size);
        assert!(release.lto && !release.debug);
        assert!(release.take("-g") && release.take("-fno-lto") && release.take("-Wall"));
        assert!(!release.take("main.math"));
        assert_eq!(
            release.compile_flags(),
            ["-std=c23", "-Os", "-g", "-mcpu=native", "-Wall"]
        );
        let debug = profiles.options(false).unwrap();
        assert_eq!(debug.compile_flags(), ["-std=c23", "-O1", "-g"]);
        let lto = Options::release();
        assert_eq!(
            lto.flags_for(Some(Compiler::Gcc)),
            ["-std=c23", "-O3", "-flto=auto"]
        );
        assert_eq!(
            lto.flags_for(Some(Compiler::Clang)),
            ["-std=c23", "-O3", "-flto=thin"]
        );
        assert!(Options::debug().link_flags().is_empty());
        let wrong: Profiles = toml::from_str("[debug]\nopt-level = 7\n").unwrap();
        assert!(wrong.options(false).is_err());
    }

    #[test]
    fn the_words_of_a_command_pick_the_profile_and_add_flags() {
        let mut wanted = Wanted::default();
        assert!(wanted.take("--release") && wanted.take("-O1") && wanted.take("-g"));
        assert!(!wanted.take("main.math"));
        let options = wanted.options(&Profiles::default()).unwrap();
        assert_eq!(options.level, Level::One);
        assert!(options.debug && options.lto);
        assert_eq!(
            Wanted::default().options(&Profiles::default()).unwrap(),
            Options::debug()
        );
    }
}
