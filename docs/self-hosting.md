# Building Hilen with Hilen

The [compiler](../compiler/hilen.toml) checks Hilen and generates C.
The [standalone driver](../standalone/hilen.toml) reads projects,
invokes the system C compiler and runs tests.

## Build on macOS

Run `make standalone` from the repository root. The [Makefile](../Makefile)
builds the seed compiler from the C files and headers in
[compiler.tar.gz](../bootstrap/compiler.tar.gz). The seed builds
the current compiler. That compiler builds the next one, which repeats
the build in a separate directory.

The final two builds must produce the same file names and identical bytes
for every C file and header. Each build has a separate home folder.
Its search path contains only `cc`, `as`, `ld` and `cat`.
The verified executable is `target/self-host/hl`.

`make install` prepares the static runtime with `hl prepare-std` and installs
the verified compiler. The first build in an empty cache also prepares the
runtime with `/usr/bin/ar`. The linker takes the object files it needs from
`libhilen.a`. See [packages](packages.md) for registry builds and imports.

## Linux compiler image

Run `docker build -t hilen:local .` at the repository root. The
[Dockerfile](../Dockerfile) builds the seed and uses it to compile the
standalone driver. The final image includes GCC, `/usr/local/bin/hl`
and the standard library prepared by `hl prepare-std`.

Run `docker run --rm --network none --read-only hilen:local hl prepare-std`
to check that the runtime archive is ready. The command prints its path.

For a shared builder, tag the image with the source commit and pin the
published digest in the application's Dockerfile. Run `hl .` in the
application directory. Mount the package cache at
`/root/.cache/hilen/packages` to keep the image's runtime cache visible.

## Tests

Run `make test-standalone` to build the compiler, build the native
network library and run the Hilen packages. Set `OPENSSL_PREFIX`
to the OpenSSL installation if it differs from
`/opt/homebrew/opt/openssl@3`.

`make package-tls` checks the OpenSSL source archive against the digest
in the Makefile and builds the static libraries from source. Run it before
`make check` to include the test of the packaged library on Apple silicon.
Run `make package-libraries` before `make check` to also test migrations
and queries with the packaged SQLite driver.

The test runner sets `HILEN_TEST_COMPILER` to the verified executable.
The [self-compilation test](../tests/self_host/main.hl) repeats the
build in an isolated folder and compares generated files.
For a separate comparison of deterministic programs, the
[integration runner](../tests/integration/runner.hl) accepts a
different compiler through `HILEN_COMPARE_RUNTIME`.

## Select tests

Use `hl test tests/integration --list` to see the registered names without building.
Use `--filter` for part of a name or `--test-name` for an exact match.
A selection with no matches fails. The runner reports all failures after the run.

For a single test, `hl test --build-only --test-name NAME PROJECT` prints
the test index and the path to the executable. Pass the index as its argument.
In Codeloom, click the run button for a Hilen test to run it normally.
Shift-click to preview a view test. Both use the compiler in the run command.
