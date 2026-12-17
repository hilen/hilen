#include "hilen_db.h"
#include <limits.h>
#include <pthread.h>
#include <stdatomic.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>

typedef enum Kind : int32_t { NIL, STRING, INTEGER, REAL, BOOLEAN, BYTES, TEXTS, SHORTS, INTS, LONGS, FLOATS, DOUBLES, BOOLS, PG_TIMESTAMP, PG_TIMESTAMPTZ, PG_JSON, PG_JSONB } Kind;
typedef struct Cell {
    Kind kind;
    char *data;
    size_t size;
} Cell;

typedef struct Pool {
    atomic_size_t refs;
    pthread_mutex_t lock;
    pthread_cond_t available;
    char *url;
    int64_t timeout, limit, opened, idle;
    void *connections[];
} Pool;

typedef struct Session {
    atomic_size_t refs;
    pthread_mutex_t lock;
    Pool *pool;
    void *connection;
} Session;

typedef struct Query {
    Session *session;
    char *sql, *error;
    int count, bound, columns;
    size_t rows, capacity;
    Cell *params, *cells;
    char **names;
    pthread_t thread;
    bool started;
    atomic_bool done;
} Query;

static _Thread_local char message[1024];

static bool fail(Query *q, const char *reason) {
    if (!q->error) {
        q->error = strdup(reason);
        if (!q->error) abort();
    }
    return false;
}

static bool assign_cell(Cell *cell, Kind kind, const void *data, size_t length) {
    if (length > INT_MAX || (length && !data)) return false;
    cell->kind = kind;
    if (kind == NIL) return true;
    cell->data = malloc(length + 1);
    if (!cell->data) return false;
    if (length) memcpy(cell->data, data, length);
    cell->data[length] = 0;
    cell->size = length;
    return true;
}

static bool columns(Query *q, int count) {
    if (!count) return true;
    q->names = calloc(count, sizeof(char *));
    if (!q->names) return fail(q, "cannot allocate columns");
    q->columns = count;
    return true;
}

static Cell *next_row(Query *q) {
    if (q->rows == q->capacity) {
        size_t n = q->capacity ? q->capacity * 2 : 8;
        if (!q->columns || n > SIZE_MAX / sizeof(Cell) / q->columns) return NULL;
        Cell *cells = realloc(q->cells, n * q->columns * sizeof(Cell));
        if (!cells) return NULL;
        q->cells = cells;
        q->capacity = n;
    }
    Cell *row = q->cells + q->rows++ * q->columns;
    memset(row, 0, q->columns * sizeof(Cell));
    return row;
}

#if defined(HILEN_SQLITE)
#include "../../sqlite/driver.h"
#elif defined(HILEN_POSTGRES)
#include "../../postgres/driver.h"
#else
#error Select one database driver
#endif

const char *hl_db_error(void) { return message; }

DbPool hl_pool(const char *url, int64_t limit, int64_t timeout) {
    if (limit < 1 || limit > 65535 || timeout < 0 || timeout > INT_MAX) return NULL;
    Pool *p = calloc(1, sizeof(Pool) + limit * sizeof(void *));
    if (!p) return NULL;
    p->url = strdup(url);
    if (!p->url) { free(p); return NULL; }
    p->refs = 1;
    p->limit = limit;
    p->timeout = timeout;
    pthread_mutex_init(&p->lock, NULL);
    pthread_cond_init(&p->available, NULL);
    return p;
}

void hl_pool_retain(DbPool pool) { atomic_fetch_add(&((Pool *)pool)->refs, 1); }

void hl_pool_drop(DbPool pool) {
    Pool *p = pool;
    if (atomic_fetch_sub(&p->refs, 1) != 1) return;
    while (p->idle) disconnect_db(p->connections[--p->idle]);
    pthread_mutex_destroy(&p->lock);
    pthread_cond_destroy(&p->available);
    free(p->url);
    free(p);
}

DbSession hl_acquire(DbPool pool) {
    Pool *p = pool;
    Session *s = calloc(1, sizeof(Session));
    if (!s) { strcpy(message, "cannot allocate session"); return NULL; }
    struct timespec end;
    clock_gettime(CLOCK_REALTIME, &end);
    end.tv_sec += p->timeout / 1000;
    end.tv_nsec += p->timeout % 1000 * 1000000;
    end.tv_sec += end.tv_nsec / 1000000000;
    end.tv_nsec %= 1000000000;
    pthread_mutex_lock(&p->lock);
    while (!p->idle && p->opened == p->limit) {
        if (pthread_cond_timedwait(&p->available, &p->lock, &end)) {
            pthread_mutex_unlock(&p->lock);
            strcpy(message, "database pool timeout");
            free(s);
            return NULL;
        }
    }
    if (p->idle) s->connection = p->connections[--p->idle];
    else p->opened++;
    pthread_mutex_unlock(&p->lock);
    if (s->connection && !healthy(s->connection)) {
        disconnect_db(s->connection);
        s->connection = NULL;
    }
    if (!s->connection) s->connection = connect_db(p->url);
    if (!s->connection) {
        pthread_mutex_lock(&p->lock);
        p->opened--;
        pthread_cond_signal(&p->available);
        pthread_mutex_unlock(&p->lock);
        free(s);
        return NULL;
    }
    s->pool = p;
    s->refs = 1;
    atomic_fetch_add(&p->refs, 1);
    pthread_mutex_init(&s->lock, NULL);
    return s;
}

void hl_retain(DbSession session) { atomic_fetch_add(&((Session *)session)->refs, 1); }

void hl_release(DbSession session) {
    Session *s = session;
    if (atomic_fetch_sub(&s->refs, 1) != 1) return;
    Pool *p = s->pool;
    bool reuse = reset_db(s->connection);
    if (!reuse) disconnect_db(s->connection);
    pthread_mutex_lock(&p->lock);
    if (reuse) p->connections[p->idle++] = s->connection;
    else p->opened--;
    pthread_cond_signal(&p->available);
    pthread_mutex_unlock(&p->lock);
    pthread_mutex_destroy(&s->lock);
    free(s);
    hl_pool_drop(p);
}

void hl_query_drop(DbQuery query) {
    Query *q = query;
    if (q->started) pthread_join(q->thread, NULL);
    for (int i = 0; i < q->bound; i++) free(q->params[i].data);
    for (int i = 0; i < q->columns; i++) free(q->names[i]);
    for (size_t i = 0; i < q->rows * q->columns; i++) free(q->cells[i].data);
    free(q->cells);
    free(q->names);
    free(q->params);
    free(q->sql);
    free(q->error);
    hl_release(q->session);
    free(q);
}

DbQuery hl_query(DbSession session, const char *sql, int64_t count) {
    if (count < 0 || count > 65535) return NULL;
    Query *q = calloc(1, sizeof(Query));
    if (!q) return NULL;
    q->session = session;
    atomic_fetch_add(&q->session->refs, 1);
    q->sql = strdup(sql);
    q->count = count;
    if (count) q->params = calloc(count, sizeof(Cell));
    if (!q->sql || (count && !q->params)) { hl_query_drop(q); return NULL; }
    return q;
}

bool hl_bind(DbQuery query, int32_t type, const uint8_t *bytes, size_t length) {
    Query *q = query;
    if (q->bound >= q->count || type < NIL || type > PG_JSONB) return false;
    if (type != BYTES && length && memchr(bytes, 0, length)) return false;
    if (!assign_cell(&q->params[q->bound], type, bytes, length)) return false;
    q->bound++;
    return true;
}

static void *run_query(void *arg) {
    Query *q = arg;
    pthread_mutex_lock(&q->session->lock);
    driver_query(q);
    pthread_mutex_unlock(&q->session->lock);
    atomic_store(&q->done, true);
    return NULL;
}

bool hl_execute(DbQuery query, bool background) {
    Query *q = query;
    if (q->bound != q->count || q->started || q->done) return false;
    if (background) {
        if (pthread_create(&q->thread, NULL, run_query, q)) return false;
        q->started = true;
    } else run_query(q);
    return true;
}

bool hl_done(DbQuery query) { return atomic_load(&((Query *)query)->done); }
const char *hl_failure(DbQuery query) { return ((Query *)query)->error; }
int64_t hl_rows(DbQuery query) { return ((Query *)query)->rows; }
int64_t hl_columns(DbQuery query) { return ((Query *)query)->columns; }
const char *hl_name(DbQuery query, int64_t col) { return ((Query *)query)->names[col]; }
static Cell *at(Query *q, int64_t row, int64_t col) { return &q->cells[row * q->columns + col]; }
int32_t hl_kind(DbQuery query, int64_t row, int64_t col) { return at(query, row, col)->kind; }
int64_t hl_size(DbQuery query, int64_t row, int64_t col) { return at(query, row, col)->size; }
bool hl_copy(DbQuery query, int64_t row, int64_t col, uint8_t *data, size_t length) {
    Cell *cell = at(query, row, col);
    if (length != cell->size) return false;
    if (length) memcpy(data, cell->data, length);
    return true;
}
