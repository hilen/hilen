# Methods that give an element with no copy

- Now: `get`, `first`, `last` and `find` give a copy of the element. The C
  of the first 3 gives its address, and `addressed` in
  `src/c_mode/import_c.rs` copies it. `find` of `std/array.math` writes
  `clone()`. A program gets a copy it wrote no `clone()` for.
- Needed: they read the element where it stays, like `xs[0]`, so a name
  that keeps it writes `clone()` or moves it out.
- Blocks: nothing.
