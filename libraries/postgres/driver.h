#include <libpq-fe.h>

bool hl_postgres_driver(void) { return true; }
static void disconnect_db(void *db) { PQfinish(db); }
static bool healthy(void *db) {
    if (PQstatus(db) != CONNECTION_OK) return false;
    PGresult *r = PQexec(db, "SELECT 1");
    bool ok = PQresultStatus(r) == PGRES_TUPLES_OK;
    PQclear(r);
    return ok;
}
static bool reset_db(void *db) {
    if (PQstatus(db) != CONNECTION_OK) return false;
    if (PQtransactionStatus(db) != PQTRANS_IDLE) {
        PGresult *r = PQexec(db, "ROLLBACK");
        PQclear(r);
    }
    if (PQtransactionStatus(db) != PQTRANS_IDLE) return false;
    PGresult *r = PQexec(db, "DISCARD ALL");
    bool ok = PQresultStatus(r) == PGRES_COMMAND_OK;
    PQclear(r);
    return ok;
}
static void *connect_db(const char *url) {
    PGconn *db = PQconnectdb(url);
    if (PQstatus(db) == CONNECTION_OK && !PQsetClientEncoding(db, "UTF8")) return db;
    snprintf(message, sizeof(message), "%s", PQerrorMessage(db));
    disconnect_db(db);
    return NULL;
}

static bool read_column(Cell *cell, PGresult *r, int row, int col) {
    if (PQgetisnull(r, row, col)) return true;
    char *value = PQgetvalue(r, row, col);
    Kind kind = STRING;
    switch (PQftype(r, col)) {
        case 16: return assign_cell(cell, BOOLEAN, *value == 't' ? "true" : "false", *value == 't' ? 4 : 5);
        case 17: {
            size_t size;
            unsigned char *data = PQunescapeBytea((unsigned char *)value, &size);
            if (!data) return false;
            bool ok = assign_cell(cell, BYTES, data, size);
            PQfreemem(data);
            return ok;
        }
        case 20: case 21: case 23: kind = INTEGER; break;
        case 700: case 701: kind = REAL; break;
    }
    return assign_cell(cell, kind, value, PQgetlength(r, row, col));
}

static void driver_query(Query *q) {
    PGconn *db = q->session->connection;
    size_t n = q->count + 1;
    const char **values = calloc(n, sizeof(char *));
    int *lengths = calloc(n, sizeof(int));
    int *formats = calloc(n, sizeof(int));
    Oid *types = calloc(n, sizeof(Oid));
    PGresult *r = NULL;
    if (!values || !lengths || !formats || !types) {
        fail(q, "cannot allocate parameters");
        goto done;
    }
    for (int i = 0; i < q->count; i++) {
        Cell c = q->params[i];
        values[i] = c.data;
        lengths[i] = c.size;
        formats[i] = c.kind == BYTES;
        static const Oid oid[] = {0, 0, 20, 701, 16, 17};
        types[i] = oid[c.kind];
    }
    r = PQexecParams(db, q->sql, q->count, types, values, lengths, formats, 0);
    if (PQresultStatus(r) == PGRES_COMMAND_OK) goto done;
    if (PQresultStatus(r) != PGRES_TUPLES_OK) {
        fail(q, PQerrorMessage(db));
        goto done;
    }
    if (!columns(q, PQnfields(r))) goto done;
    for (int i = 0; i < q->columns; i++) {
        if (!(q->names[i] = strdup(PQfname(r, i)))) { fail(q, "cannot read column name"); goto done; }
    }
    for (int j = 0; j < PQntuples(r); j++) {
        Cell *row = next_row(q);
        if (!row) { fail(q, "cannot allocate row"); goto done; }
        for (int i = 0; i < q->columns; i++) {
            if (!read_column(row + i, r, j, i)) { fail(q, "cannot read column"); goto done; }
        }
    }
done:
    PQclear(r);
    free(values);
    free(lengths);
    free(formats);
    free(types);
}
