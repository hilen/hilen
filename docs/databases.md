# Databases

Add `db` and the driver packages the app needs. The
[SQLite example](../examples/libraries/sqlite) shows the project layout.
When using both drivers, select each explicitly with `sqlite.open_database`
or `postgres.open_database`. See the [two-driver test](../tests/sources/database/persistence/both.hl).

## Build a driver from source

Run `make sqlite` to prepare SQLite with the
[Hilen file system](../libraries/sqlite/native/vfs.c). The build uses
rollback journals and omits write-ahead logging. Run `make postgres`
to prepare TLS and the PostgreSQL release folder. The client implements
the [wire protocol](../libraries/postgres/wire.hl) in Hilen. The application
does not link a system copy of SQLite or libpq.

The server tools are needed for tests against a local PostgreSQL instance.
Set `PG_PREFIX` to its installation prefix if it differs from `target/pg`.
`make test-database-packages` exercises the compiled packages, including
persistence across processes and both drivers in the same app.

## Connections and queries

`open_database` takes a SQLite path or a PostgreSQL connection string.
`open_pool` also takes a connection limit and a wait timeout in milliseconds.
Call `acquire` for a connection. Dropping it returns it to the pool.
Use the same connection for `begin`, all statements and `commit` or `rollback`.

PostgreSQL accepts `host=localhost dbname=shop` and connection URLs such as
`postgresql://alice:p%40ss@localhost:5432/shop?application_name=orders`.
Both `postgresql://` and `postgres://` work. Put IPv6 hosts in brackets,
as in `postgres://[::1]/shop`. Encode reserved characters in each part
separately. For example, `%40` in a password means `@`.

Query parameters use the same keys as the key=value format and override
the corresponding URL parts. Missing parts use the same environment
variables and defaults as the key=value format.

The default `sslmode=prefer` keeps the same connection in plain text only
when the server explicitly declines encryption. A failed handshake or
certificate check ends the connection. Both `require` and `verify-full`
require encryption and a trusted certificate for the host. Use
`sslrootcert` for a private root certificate. Use `disable` to skip encryption.

Prefer `query_async` for applications. Await its result and propagate errors
with `?`. Use `query` for synchronous calls. Both take a literal statement
and a list of bound values. Write `$1`, `$2` and so on in the statement.
Use `db.bind` for each value. Null, empty text and empty bytes are distinct.

Read columns by name with `get` or use `mapped_async` to read rows into
structs. Column names must match the fields. The compiler checks field names
and types in [builder queries](../tests/sources/database/builder.hl).
Raw queries check returned values when decoding rows.

## PostgreSQL values

Use `db.bind` for one-dimensional arrays of integers, floating-point
numbers, booleans, text or `db.Uuid` values. An array can be empty or hold
optional values. A byte array stays binary. The SQLite driver rejects
PostgreSQL arrays.

Use `Uuid.parse` to validate and normalize UUID text. Bind a `db.Uuid`
directly. PostgreSQL uses its `uuid` type, and SQLite stores the UUID as
text. An array of UUIDs binds as PostgreSQL `uuid[]`. Map UUID columns to
`Uuid` fields to read typed values.

Bind enum cases without fields directly. Their labels use `snake_case`
unless the enum declares another name. PostgreSQL can infer a native enum
type from the SQL statement. SQLite stores its label as text. Use enum
fields in mapped rows to read those labels back as cases.

Use `db.Timestamp` for microseconds since the Unix epoch. Set `zoned` to
false for a timestamp without a time zone. The `instant` method returns
a Hilen time with millisecond precision. Use `db.json_value` to encode
a value as jsonb and `db.JsonValue.decode` to read it. A document holding
the text `null` is distinct from a missing database value.

## Generate models

The `hl db` commands run [psql](https://www.postgresql.org/docs/current/app-psql.html)
using its connection environment. Select the database before running them.

- `hl db migrate` applies SQL files from `migrations` in filename order.
  Use numbered filenames. Each file runs in its own transaction. The
  command checks the recorded digest before skipping an applied file.
  It uses an existing SQLx history table when present.
  Use `hl db migrate <folder> --history <table>` to create or use a named
  SQLx-compatible history table. This keeps independent migration sets
  separate in one database.
- `hl db generate` reads the current schema and writes `models_generated.hl`.
  It generates row types, inserts, lookups by primary key, updates,
  deletes and methods for foreign keys. Keep manual methods in a separate
  file. The command refuses to overwrite an edited output file.

Both commands accept a path after the command name. For migration this
is the input directory. For generation this is the output file.

## Migrations and tests

Use `db.transaction` for work that returns a value and `db.transaction_unit`
for work that returns `Result` without a value. Both commit successful work
and roll back on error.

Use `db.migrate` to apply a schema change. It takes a connection, an integer
version and a function.
It records the version and runs the function in one transaction.
It skips recorded versions and rolls back on error.

`make check-full` includes the SQLite and compiler tests. Run `make test-postgres`
with a built compiler and a PostgreSQL installation that includes `initdb`
and `pg_ctl`. The test starts a temporary server with password authentication on a
private local socket and a loopback port. It uses Python 3 to select the port.

For the [password login tests](../tests/sources/database/login/run.sh), set
`HILEN_IMAGE` to a Linux image built from the project Dockerfile.
Run `make postgres` and then `sh tests/sources/database/login/run.sh source`.
For a packaged build, set `HILEN_REGISTRY` to the absolute path of a local
registry with the release and its dependencies. Run
`sh tests/sources/database/login/run.sh package`. Both runs query PostgreSQL 17
with and without encryption and check the transport reported by the server.
