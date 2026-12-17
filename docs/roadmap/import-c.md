# C structs, callbacks and pointers in `import C`

- Now: a function of an `import C` block takes and gives only numbers, `Bool`,
  texts and handles, as defined in `compiler/foreign.hl`. A Hilen struct is a
  struct of C, see `compiler/emit.hl`, but no call gives one to C.
- Needed: structs passed to C by address, and by value as the C rules of each
  platform say, C callbacks into Hilen code, and pointers to raw memory, like
  the bytes of a `[U8]`.
- Blocks: a direct binding of C libraries that use these, like `webgpu.h`. The
  GPU library does not wait for it, it goes through a flat wrapper, see
  [gpu.md](gpu.md#how-hilen-reaches-webgpuh).
