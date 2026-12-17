# C structs, callbacks and pointers in `import C`

- An imported function can take a byte array as a pointer and a length.
  Use `mut` for a buffer that C writes to. Functions also accept numbers,
  `Bool`, text and handles. A Hilen struct is a struct of C, see `compiler/emit.hl`, but no call gives one to C.
- Needed: structs passed to C by address, and by value as the C rules of each
  platform say, C callbacks into Hilen code, and general raw pointers.
- Blocks: a direct binding of C libraries that use these, like `webgpu.h`. The
  GPU library does not wait for it, it goes through a flat wrapper, see
  [gpu.md](gpu.md#how-hilen-reaches-webgpuh).
