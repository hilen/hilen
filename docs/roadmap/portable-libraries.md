# Portable library files

A Hilen library is built once for each CPU. On ARM64 that is 1 object. The
same object links into native programs for Linux, macOS, iOS and Android, and
later Windows. Each program is still compiled and linked for its own system,
by the linker of that system. A library and its dependencies are never built
again for a system. 1 program file that runs on every system is no goal here.

## Current format

The [package registry](../packages.md) keeps the source and the binary
in separate files for each release. The `.hllib` contains a native archive
on macOS arm64 and a native object on Linux x64. Other targets build from source.

The [archive writer](../../standalone/archive.hl) stores the public Hilen
code, signatures, dependencies, target identity and machine code.
The loader checks the compiler and target before using an archive.
A project selects a compiled library with `lib = "libs/shapes.hllib"`
or a source folder with `path = "../shapes"`.

## Stable ABI

The goal is for any Hilen compiler version to link libraries built by
any other version for the same target. One application should be able
to mix older and newer libraries without recompiling them.

Define a stable application binary interface, or ABI. Specify how code
names symbols, passes arguments, returns values, lays out data and
transfers ownership across library boundaries. Include the runtime
functions that compiled libraries call.

Record the ABI and required features in each `.hllib`. Keep the archive
format readable across compiler versions. Test both directions by linking
an older application build with a newer library and a newer application
build with an older library. Run both and check that values and memory
ownership survive calls across the boundary.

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

The plan below works because the ARM64 rules of the 5 systems are close
enough. 1 set of flags removes the differences that flags can fix, and the
boundary rules avoid the rest.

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

A Hilen library built once for each CPU needs none of this. The program links
the C library, the system calls and the linker of its own system.

## How 1 object travels

- The library is compiled with 1 set of flags that is safe on every ARM64
  system:

  ```
  --target=aarch64-unknown-linux-gnu -ffreestanding -ffixed-x18 -fsigned-char
  -fno-stack-protector -fstack-clash-protection -mno-outline-atomics
  -fno-math-errno -fPIE -fno-omit-frame-pointer -mfix-cortex-a53-835769
  ```

  `-fPIE` is required. With `-fno-pic` the linker of Android refuses a table
  of pointers in read-only data.
- The library object calls only the Hilen runtime, a few plain C functions
  and the helpers of the C compiler. The runtime, `libhilen.a`, is built once
  for each system and ships with `hl`. It makes the calls into the system.
- A converter writes the same machine code into the object format of each
  system: ELF, Mach-O or COFF.

## The boundary rules

These hold at every call between library code and the runtime or the program:

- No varargs and no `va_list`.
- No `bool`, 8 bit or 16 bit argument by value into code built for a system.
- No `bool`, 8 bit or 16 bit result from library code to code built for a
  system. Code built for an Apple system expects such a result widened to 32
  bits, and code built with the Linux rules does not widen it.
- At most 8 integer and 8 floating point arguments.
- No `__int128` by value.
- No data of the C library, like `stderr` and `stdout`.
- No `long`, `long double` or `wchar_t`.
- No thread locals.

## Decisions

- Libraries link statically into native programs. Nothing is loaded at run
  time.
- Linking goes by symbol name, with no versioned table of function pointers.
- No zig, anywhere.
- The tools of this work are written in Hilen.
- The C dependencies are ported or rewritten in Hilen. A fork is allowed.
  There is no `.hllib` that holds a C archive for each system.
- Linux is 1 target. Hilen has no musl target.
- Windows on ARM64 comes last.

## Done: the C that hilen writes needs no C library

- It includes no header of the C library. It includes only the headers of
  the C compiler, like `stdint.h` and `stddef.h`, and the headers of `std`.
- Plain functions are compiler builtins, like `__builtin_memcpy`,
  `__builtin_strlen`, `__builtin_pow` and the other math functions. The C
  compiler can still inline them.
- Output, `exit`, the environment, memory and the parse of a real number go
  through small runtime functions in `std/core.h`: `hl_write`, `hl_flush`,
  `hl_exit`, `hl_at_exit`, `hl_variable`, `hl_parse_real`, `hl_alloc`,
  `hl_alloc_zero`, `hl_resize` and `hl_free`. A program with no runtime links
  only this 1 small object of `libhilen.a`.
- The generated C builds each error message itself and writes it in pieces
  with `hl_write`. It needs no memory, so it works when memory runs out.
- A real number literal is a C literal, not a call of `strtod`.
- `print` with values calls `hilen_print_parts` with an array of `HilenPart`.
  `hilen_format_parts` builds a text the same way. A line of 1 text calls
  `hilen_print_text_line`.
- The runtime functions that took a small value by value take an `int32_t`.
  `hl_child_open` takes 8 arguments: the folder and the 3 streams come in 1
  packed list. `hilen_int128_shift` takes its amount through a pointer. The 4
  callback types that compare return an `int32_t`.
- `HilenFile` and `HilenChild` are opaque, so `file.h` and `process.h` include
  no `stdio.h` and no `pthread.h`.
- A function that another object can call returns a `Bool`, `I8`, `U8`,
  `I16`, `U16` or an enum of 1 byte as an `int32_t`, see `result_type` in
  `compiler/emit.hl`.

How it is proven:

- Before a sample of `tests/sources/emission` is built, its C must compile
  with `-ffreestanding -nostdinc` and only the headers of the C compiler. A
  header of the C library then fails as a missing file, and a function or
  data of the C library fails as undeclared.
- The C of `libraries/log` compiles the same way. Its object names only
  runtime functions, `memcmp`, `memcpy`, `strchr` and `strlen`, and the
  compiler helpers `__aarch64_ldadd8_acq_rel`, `__udivti3`, `__umodti3` and
  `__fixunsdfti`.
- The seed builds the compiler, which then builds itself twice, and the last
  2 builds write the same C.
- A hand-written C object, compiled once on Linux, passes its 11 checks on
  Linux, macOS, the iOS simulator and Android. Its files are on m1 in
  `~/.local/share/hlport/proof`, with `elf2macho.hl`, the converter to
  Mach-O.

Not proven yet:

- A build of the new C on macOS and for the web target. The web runtime files
  compile.
- That an object with the portable flags links and runs with the C of hilen.
  The proof above used hand-written C.

## Left to do

1. The compiler helpers `__divti3`, `__udivti3`, `__umodti3` and
   `__fixunsdfti` leave library code or move into the runtime. They come from
   division of 128 bit integers and from a real number turned into a 128 bit
   integer.
2. `libraries/log` is built once with the portable flags. Its object may name
   only runtime functions and the plain functions `memcpy`, `memmove`,
   `memset`, `memcmp`, `strlen`, `strchr` and the math functions.
3. The converter goes into the compiler, in Hilen. Its start is
   `elf2macho.hl`, which writes Mach-O for macOS, iOS and the iOS simulator.
   It still needs COFF for Windows, unwind tables, relocations with an
   offset to an undefined symbol, which need `ARM64_RELOC_ADDEND` on Mach-O,
   and dead stripping with `MH_SUBSECTIONS_VIA_SYMBOLS`. The generated C
   shares 2 counters of the runtime as data, `hilen_live` and
   `hilen_clones`, so the converter also carries relocations to data.
4. The converted `log` is linked and run on every target.
5. The `.hllib` holds 1 object for each CPU. Its identity today is the output
   of `cc -dumpmachine`, in `object_identity` of `standalone/archive.hl`.
   `build_library` there writes the object, `standalone/runtime.hl` builds
   `libhilen.a` for each machine, and `standalone/main.hl` has
   `compiler_arguments`.
6. The C dependencies become portable:
   - a small portable C layer of own headers and code, compiled with the
     portable flags, which calls the Hilen runtime
   - SQLite with `SQLITE_OS_OTHER=1` and a file layer, a VFS, on the Hilen
     runtime
   - Expat as it is, with its debug output and its seed replaced
   - OpenSSL as a small fork that replaces about 15 system files and adds a
     file for threads
   - libpq and ICU rewritten in Hilen. The rewrite of ICU also removes the
     `dlopen` of `std/machine.c`.
   - a regex engine, not chosen yet
7. Windows on ARM64. The C of the runtime includes POSIX headers like
   `dirent.h`, `unistd.h` and `sys/stat.h`, which Windows does not have, see
   [the platform plan](platforms.md). `import C "sqlite3"` becomes the flag
   `-lsqlite3` in `compiler_arguments`, and a linker of Windows names a
   library another way.

## Open questions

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
- [Cosmopolitan](https://github.com/jart/cosmopolitan)
- [Cosmopolitan, `libc/calls/write.c`](https://github.com/jart/cosmopolitan/blob/master/libc/calls/write.c)
- [Cosmopolitan, `libc/dce.h`](https://github.com/jart/cosmopolitan/blob/master/libc/dce.h)
- [Cosmopolitan, `libc/sysv/syscalls.sh`](https://github.com/jart/cosmopolitan/blob/master/libc/sysv/syscalls.sh)
- [Hacker News, GPU drivers need dynamic libraries](https://hn.nuxt.dev/item/46762882)
- [Hugging Face, Mozilla on flags of Windows Defender](https://huggingface.co/Mozilla/llava-v1.5-7b-llamafile/discussions/7)
