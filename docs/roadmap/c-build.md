# C files and library folders in a project

- `import C "sqlite3"` links the library as `-lsqlite3`. Published
  [packages](../packages.md) can supply static libraries and headers.
  A build compiles the generated C and links the cached runtime.
  A project cannot name C files of its own in the manifest.
- Needed: the project file names C files, which the build compiles with `cc`
  and links into the program, and folders that hold the C libraries it links.
- Blocks: the [GPU library](gpu.md) on native. Its wrapper is a C file, and
  Dawn is not a library of the system. Also pidigits in
  [the benchmarks](../../benchmarks/README.md), GMP is in `/opt/homebrew/lib`
  on kotik.
