#ifndef HILEN_DB_H
#define HILEN_DB_H
#include <stdbool.h>
#include <stdint.h>
#include <stddef.h>

typedef void *DbPool;
typedef void *DbSession;
typedef void *DbQuery;
bool hl_sqlite_driver(void);
bool hl_postgres_driver(void);
DbPool hl_pool(const char *url, int64_t limit, int64_t timeout);
void hl_pool_retain(DbPool pool);
void hl_pool_drop(DbPool pool);
DbSession hl_acquire(DbPool pool);
void hl_retain(DbSession session);
void hl_release(DbSession session);
const char *hl_db_error(void);
DbQuery hl_query(DbSession session, const char *sql, int64_t count);
void hl_query_drop(DbQuery q);
bool hl_bind(DbQuery q, int32_t type, const uint8_t *bytes, size_t length);
bool hl_execute(DbQuery q, bool background);
bool hl_done(DbQuery q);
const char *hl_failure(DbQuery q);
int64_t hl_rows(DbQuery q);
int64_t hl_columns(DbQuery q);
const char *hl_name(DbQuery q, int64_t col);
int32_t hl_kind(DbQuery q, int64_t row, int64_t col);
int64_t hl_size(DbQuery q, int64_t row, int64_t col);
bool hl_copy(DbQuery q, int64_t row, int64_t col, uint8_t *data, size_t length);
#endif
