# Hilen package registry

## Publishing

Local [portable builds](../packages.md#portable-libraries) and
registry publication have separate rules. A successful local portability
test says nothing about the format served by the registry.

The publisher runs `hl publish` in the library project. Hilen compiles the
library on the publisher's machine. The [publisher](../../driver/registry.hl)
builds `macos-arm64.hllib` on Apple silicon. The registry accepts one
macOS arm64 object per binary release. The release includes the manifest,
public interface, dependency versions, checksums and compiled library.
`--binary-only` omits separate source files. Public generic definitions
can still include code.

The [distribution checklist](portable-libraries.md#distribution) covers
validation in the compiler and registry, native files, older lock files,
source visibility and release order. The upload and installation checks
use an isolated registry. Live rollout is separate.

The registry stores and serves releases. It never builds or runs submitted
code. Publishing needs no build worker, virtual machine or GitHub workflow.
GitHub is for authentication only.

Anyone with a GitHub account can publish under their username, for example
`anna/geo`. Short names such as `geo` are reserved for official Hilen
libraries. A published version cannot be overwritten.

A native source release uses `hl publish --source-only` and has no binary.
Its signed index covers the native headers and the Hilen sources.
The application build resolves its system dependencies through `pkg-config`.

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

## Planned support for compiler updates

Let publishers add a binary for a new compiler to an existing package
version when the source and manifest are unchanged. Keep each signed
build immutable. Select a build by target and [ABI compatibility](portable-libraries.md#stable-abi).
Reuse it across compiler versions and record its checksum in the lock file.

An application should be able to pick up a compatible `tls` binary
without requiring new releases of `web` or any package that depends on
`web`. Existing lock files must still resolve to their original builds.

## Service

The [registry service](https://github.com/hilen/registry) is written in Hilen.
[libs.hilen.dev](https://libs.hilen.dev) serves the package API and a
searchable list of packages with versions, install commands and download
counts. Each version shows its binaries, their sizes and its source files.
The counter tracks completed `.hllib` transfers.
[hilen.dev](https://hilen.dev) hosts the language website.

Beekeeper runs the service through a Cloudflare tunnel. SQLite holds the
metadata. The deployment data folder holds the database and release files.
