#include <sqlite3.h>

bool hl_sqlite_driver(void) { return sqlite3_libversion_number() > 0; }
static void disconnect_db(void *db) { sqlite3_close_v2(db); }
static bool healthy(void *db) { return sqlite3_get_autocommit(db) != 0; }
static bool reset_db(void *db) {
    return healthy(db) || sqlite3_exec(db, "ROLLBACK", NULL, NULL, NULL) == SQLITE_OK;
}
static void *connect_db(const char *url) {
    sqlite3 *db = NULL;
    if (sqlite3_open(url, &db) == SQLITE_OK) return db;
    snprintf(message, sizeof(message), "%s", sqlite3_errmsg(db));
    disconnect_db(db);
    return NULL;
}

static bool bind_sqlite(Query *q, sqlite3_stmt *stmt) {
    if (sqlite3_bind_parameter_count(stmt) != q->count) return fail(q, "wrong parameter count");
    for (int i = 0; i < q->count; i++) {
        char key[16];
        snprintf(key, sizeof(key), "$%d", i + 1);
        int index = sqlite3_bind_parameter_index(stmt, key);
        if (!index) return fail(q, "expected consecutive $1, $2 parameters");
        Cell c = q->params[i];
        int rc = SQLITE_ERROR;
        switch (c.kind) {
            case NIL: rc = sqlite3_bind_null(stmt, index); break;
            case STRING: rc = sqlite3_bind_text(stmt, index, c.data, c.size, SQLITE_STATIC); break;
            case INTEGER: rc = sqlite3_bind_int64(stmt, index, strtoll(c.data, NULL, 10)); break;
            case REAL: rc = sqlite3_bind_double(stmt, index, strtod(c.data, NULL)); break;
            case BOOLEAN: rc = sqlite3_bind_int(stmt, index, !strcmp(c.data, "true")); break;
            default: return fail(q, "SQLite does not support array parameters");
            case BYTES: rc = sqlite3_bind_blob(stmt, index, c.data, c.size, SQLITE_STATIC); break;
        }
        if (rc != SQLITE_OK) return fail(q, "cannot bind parameter");
    }
    return true;
}

static void driver_query(Query *q) {
    sqlite3 *db = q->session->connection;
    sqlite3_stmt *stmt = NULL;
    const char *tail;
    if (sqlite3_prepare_v2(db, q->sql, -1, &stmt, &tail) != SQLITE_OK) {
        fail(q, sqlite3_errmsg(db));
        return;
    }
    if (!stmt || tail[strspn(tail, " \n\t\r")]) fail(q, "expected one statement");
    else if (bind_sqlite(q, stmt) && columns(q, sqlite3_column_count(stmt))) {
        for (int i = 0; i < q->columns; i++) {
            const char *name = sqlite3_column_name(stmt, i);
            if (!name || !(q->names[i] = strdup(name))) { fail(q, "cannot read column name"); break; }
        }
        while (!q->error) {
            int rc = sqlite3_step(stmt);
            if (rc == SQLITE_DONE) break;
            if (rc != SQLITE_ROW) { fail(q, sqlite3_errmsg(db)); break; }
            Cell *row = next_row(q);
            if (!row) { fail(q, "cannot allocate row"); break; }
            for (int i = 0; i < q->columns; i++) {
                int type = sqlite3_column_type(stmt, i);
                if (type == SQLITE_NULL) continue;
                Kind kind = type == SQLITE_BLOB ? BYTES : type == SQLITE_INTEGER ? INTEGER :
                            type == SQLITE_FLOAT ? REAL : STRING;
                const void *data = kind == BYTES ? sqlite3_column_blob(stmt, i) : (const void *)sqlite3_column_text(stmt, i);
                if (!assign_cell(row + i, kind, data, sqlite3_column_bytes(stmt, i))) {
                    fail(q, "cannot read column");
                    break;
                }
            }
        }
    }
    sqlite3_finalize(stmt);
}
