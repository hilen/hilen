#ifndef HILEN_DB_H
#define HILEN_DB_H
#include <stdbool.h>
#include <stdint.h>
#include <stddef.h>

typedef void *DbPool;
typedef void *DbSession;
typedef void *DbQuery;
typedef enum DbKind : int32_t {
    DB_NIL, DB_STRING, DB_INTEGER, DB_REAL, DB_BOOLEAN, DB_BYTES, DB_TEXTS, DB_SHORTS,
    DB_INTS, DB_LONGS, DB_FLOATS, DB_DOUBLES, DB_BOOLS, DB_PG_TIMESTAMP,
    DB_PG_TIMESTAMPTZ, DB_PG_JSON, DB_PG_JSONB, DB_PG_UUID, DB_PG_UUIDS
} DbKind;

typedef struct DbCell {
    DbKind kind;
    char *data;
    size_t size;
} DbCell;

typedef struct DbRequest {
    void *connection;
    char *sql, *error;
    int count, bound, columns;
    size_t rows, capacity;
    DbCell *params, *cells;
    char **names;
    _Atomic bool cancelled;
    bool script;
} DbRequest;

typedef struct DbDriver {
    void *(*connect)(const char *);
    void (*disconnect)(void *);
    bool (*healthy)(void *);
    bool (*reset)(void *);
    void (*query)(DbRequest *);
    void (*interrupt)(void *);
} DbDriver;

bool hl_db_fail(DbRequest *q, const char *reason);
bool hl_db_assign(DbCell *cell, DbKind kind, const void *data, size_t length);
bool hl_db_columns(DbRequest *q, int count);
bool hl_db_column_name(DbRequest *q, int index, const char *name);
DbCell *hl_db_next_row(DbRequest *q);
DbPool hl_db_new(const DbDriver *driver, const char *url, int64_t limit, int64_t timeout);
DbPool hl_sqlite_pool(const char *url, int64_t limit, int64_t timeout);
DbPool hl_postgres_pool(const char *url, int64_t limit, int64_t timeout);
DbPool hl_pool(const char *url, int64_t limit, int64_t timeout);
#ifdef HILEN_POSTGRES_DEFAULT
DbPool hl_pool(const char *url, int64_t limit, int64_t timeout) {
    return hl_postgres_pool(url, limit, timeout);
}
#endif
void hl_pool_retain(DbPool pool);
void hl_pool_drop(DbPool pool);
DbSession hl_acquire(DbPool pool);
void hl_retain(DbSession session);
void hl_release(DbSession session);
const char *hl_db_error(void);
DbQuery hl_query(DbSession session, const char *sql, int64_t count);
DbQuery hl_query_script(DbSession session, const char *sql);
void hl_query_drop(DbQuery q);
bool hl_bind(DbQuery q, int32_t type, const uint8_t *bytes, size_t length);
bool hl_execute(DbQuery q, bool background);
const char *hl_failure(DbQuery q);
int64_t hl_rows(DbQuery q);
int64_t hl_columns(DbQuery q);
const char *hl_name(DbQuery q, int64_t col);
int32_t hl_kind(DbQuery q, int64_t row, int64_t col);
int64_t hl_size(DbQuery q, int64_t row, int64_t col);
bool hl_copy(DbQuery q, int64_t row, int64_t col, uint8_t *data, size_t length);
#endif
