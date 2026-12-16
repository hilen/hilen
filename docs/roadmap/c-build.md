# C files and library folders in a project

- Now: `import C "sqlite3"` links the library as `-lsqlite3`, so the linker
  finds it only in the folders of the system. A project cannot name C files of
  its own. A build compiles only the C that hilen writes of each Hilen file, and
  the C files of the standard library in `std/`.
- Needed: the project file names C files, which the build compiles with `cc`
  and links into the program, and folders that hold the C libraries it links.
- Blocks: the [GPU library](gpu.md) on native. Its wrapper is a C file, and
  Dawn is not a library of the system. Also pidigits in
  [the benchmarks](../../benchmarks/README.md), GMP is in `/opt/homebrew/lib`
  on kotik.
