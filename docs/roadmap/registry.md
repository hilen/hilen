# Hilen package registry

## Publishing

The publisher runs `hl publish` in the library project. Hilen compiles the
library on the publisher's machine and uploads the complete release. It
includes the source, manifest, public interface, dependency versions,
checksums and compiled library. The registry accepts macOS arm64 and
Linux x64 builds with separate signed indexes for the same sources.

The registry stores and serves releases. It never builds or runs submitted
code. Publishing needs no build worker, virtual machine or GitHub workflow.
GitHub is for authentication only.

Anyone with a GitHub account can publish under their username, for example
`anna/geo`. Short names such as `geo` are reserved for official Hilen
libraries. A published version cannot be overwritten.

## Installing

Browsing and downloading require no account. The package manager is part
of `hl`. It supports login, publishing, search, package details, adding,
updating and removing dependencies.

Download a compatible binary when available. Otherwise compile the source
once on the user's machine and share the cached result across projects.
Keep exact dependency versions and checksums in the lock file.

Verify the registry signature on the release index and check each file
against its checksum. The signature identifies the release accepted by the
registry. It does not prove that the binary matches the published source.

## Service

The [registry service](https://github.com/hilen/registry) is written in Hilen.
[libs.hilen.dev](https://libs.hilen.dev) serves the package API and a
searchable list of packages with versions, install commands and download
counts. Each version shows its binaries, their sizes and its source files.
The counter tracks completed `.hllib` transfers.
[hilen.dev](https://hilen.dev) hosts the language website.

Beekeeper runs the service through a Cloudflare tunnel. SQLite holds the
metadata. The deployment data folder holds the database and release files.
