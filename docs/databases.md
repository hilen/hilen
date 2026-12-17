# Databases

Run `hl add db` and add one driver with `hl add sqlite` or `hl add postgres`.
On Apple silicon the registry packages include the native drivers.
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

## Migrations and tests

Use `db.migrate` to apply a schema change. It takes a connection, an integer
version and a function.
It records the version and runs the function in one transaction.
It skips recorded versions and rolls back on error.

`make check` includes the SQLite and compiler tests. Run `make test-postgres`
with a built compiler and a PostgreSQL installation that includes `initdb`
and `pg_ctl`. The test starts a temporary server on a private local socket.
