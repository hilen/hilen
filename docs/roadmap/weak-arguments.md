# A new heap given straight to a `Weak` parameter

- Now: in `check(tree(depth))`, where `tree` gives a `Heap<Node>` and `check`
  takes a `Weak<Node>`, the heap is freed before `check` reads it. The
  program stops with `the Node of this Weak is gone`.
- Needed: the heap stays until the call returns.
- Blocks: nothing, `benchmarks/binarytrees` keeps each tree in a local first.
