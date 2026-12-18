# Databases

Run `hl add db` and add one driver with `hl add sqlite` or `hl add postgres`.
The macOS arm64 and Linux x64 packages include the native drivers.
The compiler rejects a project that includes both drivers.
The [SQLite example](../examples/libraries/sqlite) shows the project layout.

## Build a driver from source

Run these commands from the repository root.

- For SQLite, run `make sqlite`. The client needs SQLite headers and `libsqlite3`.
- For PostgreSQL, set `PG_PREFIX` to the PostgreSQL installation folder and
  run `make postgres`. The default folder is `target/pg`.

Pass `-Ilibraries/db/native -Ltarget/native` to `hl run` before the project
path. For PostgreSQL also pass `-I"$PG_PREFIX/include" -L"$PG_PREFIX/lib"`.
The PostgreSQL driver links [libpq](https://www.postgresql.org/docs/current/libpq.html).

## Connections and queries

`open_database` takes a SQLite path or a PostgreSQL connection string.
`open_pool` also takes a connection limit and a wait timeout in milliseconds.
Call `acquire` for a connection. Dropping it returns it to the pool.
Use the same connection for `begin`, all statements and `commit` or `rollback`.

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
numbers, booleans or text. An array can be empty or hold optional values.
A byte array stays binary. The SQLite driver rejects PostgreSQL arrays.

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
- `hl db generate` reads the current schema and writes `models_generated.hl`.
  It generates row types, inserts, lookups by primary key, updates,
  deletes and methods for foreign keys. Keep manual methods in a separate
  file. The command refuses to overwrite an edited output file.

Both commands accept a path after the command name. For migration this
is the input directory. For generation this is the output file.

## Migrations and tests

Use `db.migrate` to apply a schema change. It takes a connection, an integer
version and a function.
It records the version and runs the function in one transaction.
It skips recorded versions and rolls back on error.

`make check-full` includes the SQLite and compiler tests. Run `make test-postgres`
with a built compiler and a PostgreSQL installation that includes `initdb`
and `pg_ctl`. The test starts a temporary server on a private local socket.
