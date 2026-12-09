# Math

Rules for an agent that works in this repo.

- The folder `examples` is the only example. It is 1 small project that shows
  the features of the language: a program in `features.math`, `numbers.math`
  and `enums.math`, and the library `geo` it uses, in `examples/geo`. Every
  new feature of the language or of the standard library is added to it, and
  no other example is made.
- A part of it that does by hand what a new feature does is changed to use the
  feature. A method `minus` becomes the sign `-`, for example.
- Every change of the compiler, of the language server or of the standard library
  is deployed at once, with no question: after the tests of the change pass, run
  `far cargo install --path . --locked` in this repo. It replaces
  `~/.cargo/bin/math` of the far account on kotik, the program codeloom runs for
  Cmd R and as the language server.
- The install alone is not the whole deploy. A language server keeps the program
  it started with, so right after the install every server of Math that runs is
  replaced by a new one, with no question. `pgrep -fl 'math lsp'` on the work
  machine lists them, each one belongs to an open codeloom.
  `hilen-inspect --app <id> app restart-server math` starts a new server in
  place of the old one in that codeloom, and the window stays open.
  `hilen-inspect apps` lists the ids. Never close and start codeloom for a
  deploy: a new window takes the keys the user types in another one. A
  codeloom that has no `restart-server` yet, or that `hilen-inspect apps` does
  not list, stays as it is, tell the user that its server is old. The deploy is
  done when the newest log of codeloom has `math starts again` and then
  `the server math is ready`, and `pgrep` lists no server from before the
  install.
