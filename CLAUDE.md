# Math

Rules for an agent that works in this repo.

- Every new feature of the language or of the standard library gets an example in
  `examples/`.
- An old example that does by hand what a new feature does is changed to use the
  feature. A method `minus` becomes the sign `-`, for example.
- Every change of the compiler, of the language server or of the standard library
  is deployed at once, with no question: after the tests of the change pass, run
  `far cargo install --path . --locked` in this repo. It replaces
  `~/.cargo/bin/math` of the far account on kotik, the program codeloom runs for
  Cmd R and as the language server.
