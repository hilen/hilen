#include <libpq-fe.h>

bool hl_postgres_driver(void) { return PQlibVersion() > 0; }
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

static bool timestamp_cell(Cell *cell, const char *text, Kind kind) {
    int year, month, day, hour, minute, second, n;
    if (sscanf(text, "%d-%d-%d %d:%d:%d%n", &year, &month, &day, &hour, &minute, &second, &n) != 6) return false;
    const char *p = text + n;
    int fraction = 0;
    if (*p == '.') {
        p++;
        for (int scale = 100000; scale && *p >= '0' && *p <= '9'; scale /= 10)
            fraction += (*p++ - '0') * scale;
    }
    int zone = 0;
    if (*p == '+' || *p == '-') {
        int sign = *p++ == '+' ? 1 : -1;
        int h = 0, m = 0, s = 0;
        if (sscanf(p, "%d:%d:%d", &h, &m, &s) < 1) return false;
        zone = sign * (3600 * h + 60 * m + s);
        p += strspn(p, "0123456789:");
    }
    if (*p || year < 1 || year > 9999) return false;
    year -= month <= 2;
    int era = year / 400, y = year % 400;
    int doy = (153 * (month + (month > 2 ? -3 : 9)) + 2) / 5 + day - 1;
    int64_t days = era * 146097 + y * 365 + y / 4 - y / 100 + doy - 719468;
    int64_t seconds = days * 86400 + hour * 3600 + minute * 60 + second - zone;
    char buffer[32];
    int size = snprintf(buffer, sizeof buffer, "%lld", (long long)(seconds * 1000000 + fraction));
    return assign_cell(cell, kind, buffer, size);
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
        case 1114: return timestamp_cell(cell, value, PG_TIMESTAMP);
        case 1184: return timestamp_cell(cell, value, PG_TIMESTAMPTZ);
        case 114: kind = PG_JSON; break;
        case 3802: kind = PG_JSONB; break;
        case 1009: case 1014: case 1015: kind = TEXTS; break;
        case 1005: kind = SHORTS; break;
        case 1007: kind = INTS; break;
        case 1016: kind = LONGS; break;
        case 1021: kind = FLOATS; break;
        case 1022: kind = DOUBLES; break;
        case 1000: kind = BOOLS; break;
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
    uint8_t *timestamps = calloc(n, 8);
    PGresult *r = NULL;
    if (!values || !lengths || !formats || !types || !timestamps) {
        fail(q, "cannot allocate parameters");
        goto done;
    }
    for (int i = 0; i < q->count; i++) {
        Cell c = q->params[i];
        values[i] = c.data;
        lengths[i] = c.size;
        formats[i] = c.kind == BYTES;
        static const Oid oid[] = {0, 0, 20, 701, 16, 17, 1009, 1005, 1007, 1016, 1021, 1022, 1000, 1114, 1184, 114, 3802};
        types[i] = oid[c.kind];
        if (c.kind == PG_TIMESTAMP || c.kind == PG_TIMESTAMPTZ) {
            // PostgreSQL binary timestamps count microseconds since 2000.
            uint64_t micros = (uint64_t)strtoll(c.data, NULL, 10) - UINT64_C(946684800000000);
            for (int j = 0; j < 8; j++)
                timestamps[i * 8 + j] = (uint8_t)(micros >> (56 - 8 * j));
            values[i] = (const char *)(timestamps + i * 8);
            formats[i] = 1;
            lengths[i] = 8;
        }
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
    free(timestamps);
}
