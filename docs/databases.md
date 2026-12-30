# Databases

See [db](https://github.com/hilen/db) for queries and transactions. The [sqlite](https://github.com/hilen/sqlite) and [postgres](https://github.com/hilen/postgres) guides cover driver setup and tests.

## Database commands

Select the PostgreSQL database before running either command.

- `hl db migrate` applies SQL files from `migrations` in filename order.
  It builds a small program with the `db` and `postgres` packages and uses
  `db.migrate_folder` to apply the files. Set `PGHOST`, `PGPORT`, `PGUSER`
  and `PGDATABASE` to select the database. The PostgreSQL driver also reads
  `PGPASSWORD` and `PGSSLMODE`. Use numbered filenames.
  The command uses `_sqlx_migrations` when it exists and `_hl_migrations`
  otherwise. It prints `applied <filename>` after each new file commits.
  Use `hl db migrate <folder> --history <table>` to create or use a named
  SQLx-compatible history table. This keeps independent migration sets
  separate in one database.
- `hl db generate` reads the current schema and writes `models_generated.hl`.
  It uses [psql](https://www.postgresql.org/docs/current/app-psql.html)
  and its connection environment.
  It generates row types, inserts, lookups by primary key, updates,
  deletes and methods for foreign keys. Keep manual methods in a separate
  file. The command refuses to overwrite an edited output file.

Both commands accept a path after the command name. For migration this
is the input directory. For generation this is the output file.

For a source build, put the library repos side by side under `../libs`. Run `make postgres` and set `HILEN_DB_LIBRARIES` to the absolute path of that directory.
