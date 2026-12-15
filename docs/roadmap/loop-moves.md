# A loop that takes the elements of its list

- Now: `for x in xs` reads each element where it is, so a body that keeps
  `x` writes `x.clone()`.
- Needed: a loop whose body moves `x` takes the list, like `for x in xs` in
  Rust, and `xs` has no value after it.
- Blocks: nothing.
