# A WebAssembly backend

- Now: a build compiles the C of a program with the `cc` of the machine it
  runs on, for that machine. No build makes WebAssembly, so no Hilen program
  runs in a browser.
- Needed: a build of the C of a program and of the standard library for
  WebAssembly. A function of an `import C` block becomes an import of the
  module, which the host page gives.
- Blocks: every browser target, the GPU library in the browser among them.
