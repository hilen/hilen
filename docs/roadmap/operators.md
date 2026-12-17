# The operators `-=`, `*=`, `/=`, `%=` and `--`

- Now: Hilen has `+=` and `++` only, see the tokens of `compiler/lexer.hl`. `x -= y`
  does not parse, so code writes `x = x - y`.
- Needed: `-=`, `*=`, `/=`, `%=` and `--`, the way `+=` and `++` work.
- Blocks: nothing, the benchmarks write the long form.
