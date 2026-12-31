# Hilen package registry

## Publishing

The [publisher](../../driver/registry.hl) builds one [portable library](../packages.md#portable-libraries)
and uploads it as `universal.hllib`. Each archive has an object per architecture,
the public interface and the required dependency interfaces. The registry checks
the objects, runtime imports and dependencies before signing the index.
`--binary-only` omits separate source files. Generic definitions can still include code.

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

## Installing

Browsing and downloading require no account. The package manager is part
of `hl`. It supports login, publishing, search, package details, adding,
updating and removing dependencies.

Installation requires a compatible universal binary. A source checkout
is an explicit dependency choice.
Keep exact dependency versions and checksums in the lock file.

Verify the registry signature on the release index and check each file
against its checksum. The signature identifies the release accepted by the
registry. It does not prove that the binary matches the published source.

## Compiler updates

Publish dependencies first. A changed binary interface requires a new
compatible release. Existing versions keep their signed files and checksums.

## Service

The [registry service](https://github.com/hilen/registry) is written in Hilen.
[libs.hilen.dev](https://libs.hilen.dev) serves the package API and a
searchable list of packages with versions, install commands and download
counts. Each version shows its binaries, their sizes and its source files.
The counter tracks completed `.hllib` transfers.
[hilen.dev](https://hilen.dev) hosts the language website.

Beekeeper runs the service through a Cloudflare tunnel. SQLite holds the
metadata. The deployment data folder holds the database and release files.
