# Portable library files

A library file that works on every system Math builds for. A program on
Linux, macOS or Windows uses the same `.mathlib`, and the compiler of the
program turns it into a native object for its own machine. The program stays
a normal program of its system, linked by the linker of that system. 1
program file that runs on every system is no goal here.

## Now

- A library file holds 3 parts: what it says about itself, its export as
  Math code, and its machine code as 1 object file for each Math file, see
  `src/libfile.rs`. The export is what the names of `export.math` stand
  for, written by the compiler.
- The machine code is for the machine that built it. The `cc` of that
  machine compiles the C of each Math file, so the objects have the CPU, the
  calling convention and the object format of that machine: Mach-O on a mac,
  ELF on Linux.
- The file names no target, and `load` in `src/build/libraries.rs` checks
  none. A library file from another system goes to `cc` as an object file,
  and the link fails there.
- `load` refuses a library file that another build of the compiler made,
  with `another compiler made this library file, build the library again`.
- A project names a library file with `lib = "libs/shapes.mathlib"` and uses
  it with no source of it. A library named by `path` is built from its
  folder at the first use, with the options of the program, and kept in the
  cache of the compiler once for each set of options.

## Why an object file does not travel

A static library of C is a bundle of object files with machine code in them.
It links only on the system it was made for, for these reasons.

- Each system has its own object format: ELF on Linux, Mach-O on macOS and
  COFF on Windows. A linker reads only its own. The linker of macOS skips an
  ELF file with `ignoring file ..., built for unknown-unsupported file format`
  and then fails on the symbols it did not find.
- The calling rules differ. x86-64 has 2 of them: Windows uses the Microsoft
  x64 convention, and every other x86 system uses the System V one, macOS
  too. Windows passes the first 4 arguments in RCX, RDX, R8 and R9 and keeps
  stack space for them. On Linux RDI holds the first argument, while on
  Windows a called function has to keep RDI as it was.
- `long` is 8 bytes on Linux and macOS and 4 bytes on Windows.
- Mach-O puts `_` in front of the name of a C function, ELF does not.
- Calls into the system differ. Linux keeps its system call numbers the same
  from version to version. Apple does not support raw system calls, and a
  macOS update can break a program that makes them. Go calls libSystem on
  macOS for this reason. The numbers of Windows change between versions, even
  between builds of Windows 11, so programs go through ntdll.
- Machine code is for 1 CPU. An x86-64 object links only into an x86-64
  program, which runs on an Apple silicon mac only under Rosetta.

A tool like objconv converts an object file between ELF, COFF, OMF and
Mach-O and renames its symbols. It changes neither the calling rules nor the
calls into the system, so it helps only for code that calls nothing of the
system and uses the same calling rules on both sides.

The container is no problem: a `.lib` of Windows starts with the same
`!<arch>` signature as a `.a` of Unix. The objects in it are.

## Portable programs are another thing

Cosmopolitan makes 1 program file that runs on Linux, macOS, Windows and the
BSDs, on AMD64 and ARM64. It does it with a C library of its own, never the
one of the system.

- The C library picks the system at run time. Its `write()` reads the
  variable `__hostos` and takes either the Unix path or the Windows path,
  `sys_writev_nt`.
- Its table of system calls has a number for each system, raw macOS numbers
  among them, which Apple does not support.
- Window toolkits and GPU drivers are dynamic libraries of each system, so
  a program of it reaches them only with work of its own.
- Virus scanners of Windows often flag its program files by mistake.

A Math library that becomes a native object on each machine needs none of
this. The program links the C library, the system calls and the linker of
its own system.

## What is portable already

- The export is Math code. A small function ships its whole body in it, so
  the program takes it into its callers itself. A body that names what
  `export.math` does not give ships as `{ .. }`.
- The C that math writes of a Math file has no code for 1 target, see
  `src/c_mode.rs`. The C compiler of each machine lays out every struct, and
  the table of each list type takes its sizes from it with `sizeof`.
- The C compiler of a machine gives each call the calling rules of that
  machine.
- The object of each C file is kept under a name made from its C and the
  flags, see `src/build/objects.rs`.
- A library from a folder is built at the first use and kept.

## The change

- The library file holds code with no target in it. The compiler of a
  program makes the machine code from it on its own machine at the first
  use, and keeps it the way it keeps the object of a C file now.
- The file can also hold ready objects for some targets, each with its
  triple. A program on such a target compiles nothing.

## The forms of the code

3 forms, none of them chosen.

### Math source

- The export already writes Math code. It would write every body, not only
  the bodies of the small functions, and also the bodies of what
  `export.math` keeps in the library.
- It is the least work. The path that builds a library from a folder does
  the rest.
- It keeps working with a newer compiler while the language stays the same.
- Anyone can read the code of the library.
- Each first use parses, checks and compiles the whole library.

### The checked program

- The typed form the compiler checks and makes code from, see
  `src/typed.rs`. Its types have no serde derives, so they need them, and the
  form needs a version.
- The form is Math's own, so it does not change with the C compiler.
- The WebAssembly backend could read it too, see
  [the roadmap](index.md#a-webassembly-backend).
- A first use skips the parse and the check.
- The form changes with the compiler. A newer compiler has to read the older
  forms, or the library is built again, which needs its source.

### The C

- The C that math writes of each Math file, the one a build compiles now,
  see `src/c_mode.rs`.
- The `cc` of the machine that uses the library compiles it, with the
  options of that build.
- Anyone can read the code of the library.
- A first use runs only `cc`, with no parse and no check of Math.
- It needs the headers of the standard library it was written for, so a
  newer compiler with other headers builds the library again, which needs
  its source.

## Needed for any form

- The file names the target of any machine code it holds, and `load` checks
  it, with a message that says which target the file is for.
- The C of the standard library builds on each system. `std/file.c` and
  `std/random.c` include POSIX headers like `dirent.h`, `unistd.h` and
  `sys/stat.h`, which Windows does not have. See
  [the roadmap](index.md#builds-for-windows-ios-and-android).
- The C functions of the standard library that library code calls keep the
  same names and the same parameters on every system.
- `import C "sqlite3"` becomes the flag `-lsqlite3`, the form of `cc`, in
  `CLinks::flags` of `src/link.rs`. A linker of Windows names a
  library another way. The file keeps the name, and the flag comes from the
  machine that links.
- The C library is on the machine that links, and its headers on the
  machine that compiles. Each `import C` block names its headers, like
  `import C "sqlite3" <sqlite3.h> {`, and the C includes them.
- `import C` has no type for the `long` of C. A C function that takes one
  gets `I64` or `I32` in the block. Its header gives C the real type and C
  converts the value, so on Windows, where a `long` has 32 bits, a bigger
  value loses its high bits.
- Texts go to C as `char *`, and a handle as the C type its line names, like
  `SQLite3 = sqlite3 *`, see `c_side` in `src/c_mode/calls.rs`. So they have
  the size of a pointer of the target.
- A library given to other people comes with no source to build it again.
  So a newer compiler reads the file of an older one, where `load` now
  refuses every other build of the compiler.

## Open questions

- Whether a library may ship its Math source in a form people can read.
- How long the first use of a big library takes in each form. Not measured.
- Which targets get ready objects in the file, if any.
- How a newer compiler reads the library file of an older one.

## Sources

- [Microsoft, x64 calling convention](https://learn.microsoft.com/en-us/cpp/build/x64-calling-convention?view=msvc-170)
- [Microsoft, x64 software conventions](https://learn.microsoft.com/cpp/build/x64-software-conventions)
- [Raymond Chen, a tour of x86-64 with the roles of its registers](https://devblogs.microsoft.com/oldnewthing/20220831-00/?p=107077)
- [GCC, x86 function attributes](https://gcc.gnu.org/onlinedocs/gcc-13.2.0/gcc/x86-Function-Attributes.html)
- [Microsoft, abstract data models](https://learn.microsoft.com/windows/win32/winprog64/abstract-data-models)
- [Apple, major 64-bit changes](https://developer.apple.com/library/content/documentation/Darwin/Conceptual/64bitPorting/transition/transition.html)
- [MacPorts ticket, the linker of macOS skips an ELF file](https://trac.macports.org/ticket/64174)
- [darwin-dev list, the leading underscore on Mach-O](https://lists.apple.com/archives/darwin-dev/2004/Nov/msg00072.html)
- [Microsoft, PE format, the archive section](https://learn.microsoft.com/en-us/windows/win32/debug/pe-format)
- [x/sys commit, raw syscalls are not a supported ABI on Darwin](https://go.googlesource.com/sys/+/45d26eb94bf33c7922ce3a86c8e5428d9d5193b1)
- [golang-nuts, Go on macOS uses libc](https://groups.google.com/g/golang-nuts/c/uX8eUeyuuAY/m/CfhlczbrAwAJ)
- [SysWhispers4, system call numbers between builds of Windows 11](https://www.mintlify.com/JoasASantos/SysWhispers4/advanced/syscall-table-updates)
- [Debian, the objconv package](https://packages.debian.org/en/sid/objconv)
- [Cosmopolitan](https://github.com/jart/cosmopolitan)
- [Cosmopolitan, `libc/calls/write.c`](https://github.com/jart/cosmopolitan/blob/master/libc/calls/write.c)
- [Cosmopolitan, `libc/dce.h`](https://github.com/jart/cosmopolitan/blob/master/libc/dce.h)
- [Cosmopolitan, `libc/sysv/syscalls.sh`](https://github.com/jart/cosmopolitan/blob/master/libc/sysv/syscalls.sh)
- [Hacker News, GPU drivers need dynamic libraries](https://hn.nuxt.dev/item/46762882)
- [Hugging Face, Mozilla on flags of Windows Defender](https://huggingface.co/Mozilla/llava-v1.5-7b-llamafile/discussions/7)
