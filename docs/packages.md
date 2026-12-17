# Hilen packages

See [Databases](databases.md) for the SQLite and PostgreSQL libraries.

Set `HILEN_REGISTRY` to a local folder or an HTTPS address.
The default is the `.hilen/registry` folder in your home directory.
Publish to a local folder. A web server can serve that folder as static files.
Use a registry you trust. The lock file checks later downloads against the
first index you accepted.

## Use a package

Run `hl add geo 1.0.0` in the project folder. Use `hl update geo 1.1.0`
to select another exact version and `hl remove geo` to remove it.
Keep `hilen.toml` and `hilen.lock` with the project. Hilen resolves indirect
dependencies and rejects conflicting versions of the same name.
Only direct dependencies are visible to your code.

A versioned project or a project with registry dependencies needs explicit
standard library imports such as `import std.file` and `import std.json`.
Unversioned projects without registry dependencies keep automatic imports
in files without an explicit standard library import.

Hilen checks the compiler and target before linking a package.
When no matching binary is listed, Hilen builds the Hilen source once.
Projects share the cache under `$XDG_CACHE_HOME/hilen` or `.cache/hilen`
in your home directory. A cached project can build offline.
Templates specialize at compile time. Builds without external headers or
concurrency can reuse a separate object for package specializations.

## Publish a library

Give the package a name and a version such as `1.0.0` in the `[package]`
section of `hilen.toml`. List public names in `export.hl`. Use exact versions
for dependencies. Run `hl publish geo` from the parent of the library folder.
Each version has its own folder and cannot be overwritten.

The release contains the manifest, top-level Hilen sources and an index
of SHA-256 checksums. On Apple silicon it also includes `macos-arm64.hllib`.
An optional second folder supplies native headers, sources and static
archives. Other targets need their own native dependencies.

For the network library, run `make package-tls` from the repository root.
After it succeeds, `hl publish libraries/tls target/package-tls` includes the
wrapper, static OpenSSL libraries and license.
