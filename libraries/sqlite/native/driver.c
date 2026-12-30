static void disconnect_db(void* db) { sqlite3_close_v2(db); }
static bool healthy(void* db) { return sqlite3_get_autocommit(db) != 0; }
static bool reset_db(void* db) {
    return healthy(db) || sqlite3_exec(db, "ROLLBACK", NULL, NULL, NULL) == SQLITE_OK;
}
static void* connect_db(const char* url) {
    if (sqlite_start() != SQLITE_OK) {
        hilen_set_thread_error("cannot initialize SQLite");
        return NULL;
    }
    sqlite3* db = NULL;
    if (sqlite3_open(url, &db) == SQLITE_OK && sqlite3_busy_timeout(db, 5000) == SQLITE_OK)
        return db;
    hilen_set_thread_error(sqlite3_errmsg(db));
    disconnect_db(db);
    return NULL;
}

static int sqlite_parameter(const char* name, int count) {
    if (!name || name[0] != '$' || name[1] < '1' || name[1] > '9') return 0;
    int number = 0;
    for (const char* p = name + 1; *p; p++) {
        if (*p < '0' || *p > '9') return 0;
        number = number * 10 + (*p - '0');
        if (number > count) return 0;
    }
    return number;
}

static bool bind_sqlite(DbRequest* q, sqlite3_stmt* stmt) {
    if (sqlite3_bind_parameter_count(stmt) != q->count) return hl_db_fail(q, "wrong parameter count");
    for (int index = 1; index <= q->count; index++) {
        int number = sqlite_parameter(sqlite3_bind_parameter_name(stmt, index), q->count);
        if (!number) return hl_db_fail(q, "expected consecutive $1, $2 parameters");
        DbCell c = q->params[number - 1];
        int rc = SQLITE_ERROR;
        switch (c.kind) {
            case DB_NIL: rc = sqlite3_bind_null(stmt, index); break;
            case DB_STRING:
            case DB_PG_UUID: rc = sqlite3_bind_text(stmt, index, c.data, c.size, SQLITE_STATIC); break;
            case DB_INTEGER: rc = sqlite3_bind_int64(stmt, index, hl_parse_i64(c.data)); break;
            case DB_REAL: rc = sqlite3_bind_double(stmt, index, hl_parse_real(c.data, c.size)); break;
            case DB_BOOLEAN: rc = sqlite3_bind_int(stmt, index, c.data[0] == 't'); break;
            default: return hl_db_fail(q, "SQLite does not support array parameters");
            case DB_BYTES: rc = sqlite3_bind_blob(stmt, index, c.data, c.size, SQLITE_STATIC); break;
        }
        if (rc != SQLITE_OK) return hl_db_fail(q, "cannot bind parameter");
    }
    return true;
}

static void driver_query(DbRequest* q) {
    sqlite3* db = q->connection;
    if (q->script) {
        if (sqlite3_exec(db, q->sql, NULL, NULL, NULL) != SQLITE_OK)
            hl_db_fail(q, sqlite3_errmsg(db));
        return;
    }
    sqlite3_stmt* stmt = NULL;
    const char* tail;
    if (sqlite3_prepare_v2(db, q->sql, -1, &stmt, &tail) != SQLITE_OK) {
        hl_db_fail(q, sqlite3_errmsg(db));
        return;
    }
    while (*tail == ' ' || *tail == '\n' || *tail == '\t' || *tail == '\r') tail++;
    if (!stmt || *tail) hl_db_fail(q, "expected one statement");
    else if (bind_sqlite(q, stmt) && hl_db_columns(q, sqlite3_column_count(stmt))) {
        for (int i = 0; i < q->columns; i++) {
            const char* name = sqlite3_column_name(stmt, i);
            if (!hl_db_column_name(q, i, name)) break;
        }
        while (!q->error && !q->cancelled) {
            int rc = sqlite3_step(stmt);
            if (rc == SQLITE_DONE) break;
            if (rc != SQLITE_ROW) { hl_db_fail(q, sqlite3_errmsg(db)); break; }
            DbCell* row = hl_db_next_row(q);
            if (!row) { hl_db_fail(q, "cannot allocate row"); break; }
            for (int i = 0; i < q->columns; i++) {
                int type = sqlite3_column_type(stmt, i);
                if (type == SQLITE_NULL) continue;
                DbKind kind = type == SQLITE_BLOB ? DB_BYTES : type == SQLITE_INTEGER ? DB_INTEGER :
                            type == SQLITE_FLOAT ? DB_REAL : DB_STRING;
                const void* data = kind == DB_BYTES ? sqlite3_column_blob(stmt, i) : (const void*)sqlite3_column_text(stmt, i);
                if (!hl_db_assign(row + i, kind, data, sqlite3_column_bytes(stmt, i))) {
                    hl_db_fail(q, "cannot read column");
                    break;
                }
            }
        }
    }
    sqlite3_finalize(stmt);
}

static void interrupt_sqlite(void* db) {
    sqlite3_interrupt(db);
}

DbPool hl_sqlite_pool(const char* url, int64_t limit, int64_t timeout) {
    static const DbDriver driver = {connect_db, disconnect_db, healthy, reset_db, driver_query, interrupt_sqlite};
    return hl_db_new(&driver, url, limit, timeout);
}

DbPool hl_pool(const char* url, int64_t limit, int64_t timeout) {
    return hl_sqlite_pool(url, limit, timeout);
}
