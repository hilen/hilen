//! The machine code of each function, kept from 1 build to the next. A
//! function is kept under a name made from its code after the bodies of
//! small functions went into it, so a build compiles only the functions
//! that changed, and a function changes with every body it has taken in.

use std::{
    fs::read,
    path::{Path, PathBuf},
};

use cranelift::codegen::{Context, binemit::Reloc};
use cranelift_module::{FuncId, Module, ModuleReloc, ModuleRelocTarget};
use serde::{Deserialize, Serialize};

use super::Generator;
use crate::{
    cache::{name_of, store},
    error::Error,
};

/// The ending of a file with the kept code of 1 function.
pub const ENDING: &str = "json";
/// The module names a function by this namespace and its number.
const FUNCTIONS: u32 = 0;
/// The module names a piece of data by this namespace and its number.
const TEXTS: u32 = 1;

/// Every kind of fix the code of a function can need. A kept fix names its
/// kind by the name of the kind in the code of Cranelift. The name
/// Cranelift prints for a kind is not used: 2 kinds print the same one.
const KINDS: [Reloc; 32] = [
    Reloc::Abs4,
    Reloc::Abs8,
    Reloc::X86PCRel4,
    Reloc::X86CallPCRel4,
    Reloc::X86CallPLTRel4,
    Reloc::X86GOTPCRel4,
    Reloc::X86SecRel,
    Reloc::Arm32Call,
    Reloc::Arm64Call,
    Reloc::S390xPCRel32Dbl,
    Reloc::S390xPLTRel32Dbl,
    Reloc::ElfX86_64TlsGd,
    Reloc::MachOX86_64Tlv,
    Reloc::MachOAarch64TlsAdrPage21,
    Reloc::MachOAarch64TlsAdrPageOff12,
    Reloc::Aarch64TlsDescAdrPage21,
    Reloc::Aarch64TlsDescLd64Lo12,
    Reloc::Aarch64TlsDescAddLo12,
    Reloc::Aarch64TlsDescCall,
    Reloc::Aarch64AdrGotPage21,
    Reloc::Aarch64AdrPrelPgHi21,
    Reloc::Aarch64AddAbsLo12Nc,
    Reloc::Aarch64Ld64GotLo12Nc,
    Reloc::RiscvCallPlt,
    Reloc::RiscvTlsGdHi20,
    Reloc::RiscvPCRelLo12I,
    Reloc::RiscvGotHi20,
    Reloc::RiscvPCRelHi20,
    Reloc::S390xTlsGd64,
    Reloc::S390xTlsGdCall,
    Reloc::PulleyPcRel,
    Reloc::PulleyCallIndirectHost,
];

/// Where a build keeps the code of its functions.
pub struct Kept<'a> {
    pub folder: &'a Path,
    /// A name for the compiler. The code another compiler made is not
    /// taken.
    pub stamp: &'a str,
}

/// The kept code of 1 function.
#[derive(Serialize, Deserialize)]
struct Entry {
    alignment: u64,
    code: Vec<u8>,
    fixes: Vec<Fix>,
}

/// A place of the code the linker fills in.
#[derive(Serialize, Deserialize)]
struct Fix {
    offset: u32,
    kind: String,
    addend: i64,
    to: To,
}

/// What a fix points at, by what it is and not by the number 1 build gave
/// it.
#[derive(Serialize, Deserialize)]
enum To {
    /// A function, by its symbol.
    Function(String),
    /// A piece of text the program prints.
    Text(String),
    /// A place in the function itself.
    Own(u32),
}

impl Generator<'_> {
    /// The file the code of a function is kept in. None for a build that
    /// keeps nothing.
    pub(super) fn kept_at(&self, context: &Context) -> Option<PathBuf> {
        let kept = self.kept?;
        let isa = self.module.isa();
        // The printed code names a text it reads only by its number in the
        // function, so each name the code reaches is a part of the key too.
        let mut reached = String::new();
        for (_, name) in context.func.params.user_named_funcs() {
            let named = match name.namespace {
                FUNCTIONS => self.symbols.get(&name.index),
                TEXTS => self.text_of.get(&name.index),
                _ => None,
            };
            reached.push_str(&format!("{named:?}\n"));
        }
        let name = name_of(&[
            kept.stamp.as_bytes(),
            isa.triple().to_string().as_bytes(),
            isa.flags().to_string().as_bytes(),
            self.stable(&context.func.display().to_string()).as_bytes(),
            reached.as_bytes(),
        ]);
        Some(kept.folder.join(format!("{name}.{ENDING}")))
    }

    /// The code of a function as Cranelift prints it, with each function
    /// and each text in it named by what it is. Cranelift prints them as
    /// the numbers of this build, like `u0:12`, and another build numbers
    /// them another way.
    fn stable(&self, code: &str) -> String {
        let mut stable = String::with_capacity(code.len());
        let mut rest = code;
        let mut before = ' ';
        while let Some(first) = rest.chars().next() {
            let named = (first == 'u' && !before.is_ascii_alphanumeric() && before != '_')
                .then(|| user_name(&rest[1..]))
                .flatten();
            let known = named.and_then(|(namespace, index, length)| {
                let name = match namespace {
                    FUNCTIONS => self.symbols.get(&index),
                    TEXTS => self.text_of.get(&index),
                    _ => None,
                };
                Some((name?, length))
            });
            match known {
                Some((name, length)) => {
                    stable.push_str(&format!("{{{name:?}}}"));
                    rest = &rest[1 + length..];
                    before = '}';
                }
                None => {
                    stable.push(first);
                    rest = &rest[first.len_utf8()..];
                    before = first;
                }
            }
        }
        stable
    }

    /// Puts the kept code of a function into the object file. False when
    /// no code is kept at `path`, or code this build cannot use.
    pub(super) fn take(&mut self, id: FuncId, path: &Path) -> Result<bool, Error> {
        if !path.is_file() {
            return Ok(false);
        }
        // A file that does not read is like none: the function is compiled
        // and its code kept again.
        let Some(entry) = read(path)
            .ok()
            .and_then(|bytes| serde_json::from_slice::<Entry>(&bytes).ok())
        else {
            return Ok(false);
        };
        let mut relocs = Vec::with_capacity(entry.fixes.len());
        for fix in &entry.fixes {
            let Some(kind) = KINDS.iter().find(|kind| kind_name(**kind) == fix.kind) else {
                return Ok(false);
            };
            let name = match &fix.to {
                To::Function(symbol) => match self.ids.get(symbol) {
                    Some(id) => ModuleRelocTarget::user(FUNCTIONS, id.as_u32()),
                    None => return Ok(false),
                },
                To::Text(text) => ModuleRelocTarget::user(TEXTS, self.text_id(text)?.as_u32()),
                To::Own(offset) => ModuleRelocTarget::FunctionOffset(id, *offset),
            };
            relocs.push(ModuleReloc {
                offset: fix.offset,
                kind: *kind,
                name,
                addend: fix.addend,
            });
        }
        self.module
            .define_function_bytes(id, entry.alignment, &entry.code, &relocs)
            .map_err(Error::backend)?;
        Ok(true)
    }

    /// Keeps the code of a function the build has just compiled. `context`
    /// still holds that code.
    pub(super) fn keep(&mut self, id: FuncId, context: &Context, path: &Path) {
        let Some(compiled) = context.compiled_code() else {
            return;
        };
        let mut fixes = Vec::new();
        for reloc in compiled.buffer.relocs() {
            let fix = ModuleReloc::from_mach_reloc(reloc, &context.func, id);
            let to = match fix.name {
                ModuleRelocTarget::User { namespace, index } => {
                    let name = match namespace {
                        FUNCTIONS => self.symbols.get(&index).cloned().map(To::Function),
                        TEXTS => self.text_of.get(&index).cloned().map(To::Text),
                        _ => None,
                    };
                    // Code that points at a thing with no name is not kept.
                    let Some(to) = name else {
                        return;
                    };
                    to
                }
                ModuleRelocTarget::FunctionOffset(_, offset) => To::Own(offset),
                // A call into the runtime of Cranelift has no symbol of
                // the program, code with one is not kept.
                ModuleRelocTarget::LibCall(_) | ModuleRelocTarget::KnownSymbol(_) => return,
            };
            fixes.push(Fix {
                offset: fix.offset,
                kind: kind_name(fix.kind),
                addend: fix.addend,
                to,
            });
        }
        let entry = Entry {
            alignment: u64::from(compiled.buffer.min_alignment),
            code: compiled.buffer.data().to_vec(),
            fixes,
        };
        let stored = serde_json::to_vec(&entry)
            .map_err(|error| error.to_string())
            .and_then(|bytes| store(&bytes, path).map_err(|error| error.to_string()));
        match stored {
            Ok(()) => self.stored = true,
            Err(error) => eprintln!("math: the code of a function was not kept: {error}"),
        }
    }
}

/// The name a kind of fix is kept under.
fn kind_name(kind: Reloc) -> String {
    format!("{kind:?}")
}

/// A name of the kind `0:12` at the start of a text, right behind a `u`:
/// its 2 numbers, and how many bytes it has.
fn user_name(text: &str) -> Option<(u32, u32, usize)> {
    let digits = |text: &str| text.bytes().take_while(u8::is_ascii_digit).count();
    let first = digits(text);
    let rest = text[first..].strip_prefix(':')?;
    let second = digits(rest);
    if first == 0 || second == 0 {
        return None;
    }
    let namespace = text[..first].parse().ok()?;
    let index = rest[..second].parse().ok()?;
    Some((namespace, index, first + 1 + second))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_of_a_build_is_2_numbers_with_a_colon() {
        assert_eq!(user_name("0:12 sig0"), Some((0, 12, 4)));
        assert_eq!(user_name("1:3"), Some((1, 3, 3)));
        assert_eq!(user_name("0:"), None);
        assert_eq!(user_name(":4"), None);
        assert_eq!(user_name("se x"), None);
    }

    #[test]
    fn every_kind_of_fix_has_a_name_of_its_own() {
        let mut names: Vec<String> = KINDS.iter().map(|kind| kind_name(*kind)).collect();
        names.sort();
        names.dedup();
        assert_eq!(names.len(), KINDS.len());
    }
}
