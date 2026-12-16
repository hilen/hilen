# A kept linker line turned off by a link that needs `LIBRARY_PATH`

- Now: `import C "gmp"` with `LIBRARY_PATH=/opt/homebrew/lib` on kotik makes
  the kept line of the linker fail, and `cc` then links. hilen tells
  `the linker fails with the line cc starts it with` and writes
  `"works":false` into `linker/line.json` of its cache, see `src/link.rs`.
  From then on every link goes through `cc`, until that file is deleted.
- Needed: a link that fails only for a reason outside the kept line does not
  turn the kept line off.
- Blocks: nothing.
