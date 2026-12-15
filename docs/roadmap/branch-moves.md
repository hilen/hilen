# A value that moves out of the branches of an `if` or a match

- Now: in `zs = if c { xs } else { ys }` each branch gives a copy of its
  local, because `taken` in `src/check/heap.rs` does not reach into the
  branches.
- Needed: a local at the end of a branch moves out, like a local behind a
  `=`.
- Blocks: nothing.
