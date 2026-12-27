#include "../std/hilen_sync.h"
#include "../std/memory.h"
#include "../std/thread.h"
#include <limits.h>
#include <stdatomic.h>

typedef struct DbCorePool {
    atomic_size_t refs;
    const DbDriver *driver;
    HilenMonitor lock;
    char *url;
    int64_t timeout, limit, opened, idle;
    void *connections[];
} DbCorePool;

typedef struct DbCoreSession {
    atomic_size_t refs;
    HilenGate gate;
    DbCorePool *pool;
    void *connection;
} DbCoreSession;

typedef struct DbCoreQuery {
    DbCoreSession *session;
    DbRequest request;
    bool started;
} DbCoreQuery;

static char *db_string(const char *text) {
    size_t size = __builtin_strlen(text) + 1;
    char *copy = hilen_storage(1, size);
    if (copy) __builtin_memcpy(copy, text, size);
    return copy;
}

bool hl_db_fail(DbRequest *q, const char *reason) {
    if (!q->error) {
        q->error = db_string(reason);
        if (!q->error) hilen_stop("cannot allocate database error");
    }
    return false;
}

bool hl_db_assign(DbCell *cell, DbKind kind, const void *data, size_t length) {
    if (length > INT_MAX || (length && !data)) return false;
    cell->kind = kind;
    if (kind == DB_NIL) return true;
    cell->data = hilen_storage(1, length + 1);
    if (!cell->data) return false;
    if (length) __builtin_memcpy(cell->data, data, length);
    cell->data[length] = 0;
    cell->size = length;
    return true;
}

bool hl_db_columns(DbRequest *q, int count) {
    if (!count) return true;
    q->names = hilen_storage(count, sizeof(char *));
    if (!q->names) return hl_db_fail(q, "cannot allocate columns");
    q->columns = count;
    return true;
}

DbCell *hl_db_next_row(DbRequest *q) {
    if (q->rows == q->capacity) {
        size_t n = q->capacity ? q->capacity * 2 : 8;
        if (!q->columns || n > SIZE_MAX / sizeof(DbCell) / q->columns) return NULL;
        DbCell *cells = hilen_resize_storage(q->cells, n * q->columns * sizeof(DbCell));
        if (!cells) return NULL;
        q->cells = cells;
        q->capacity = n;
    }
    DbCell *row = q->cells + q->rows++ * q->columns;
    __builtin_memset(row, 0, q->columns * sizeof(DbCell));
    return row;
}

bool hl_db_column_name(DbRequest *q, int index, const char *name) {
    if (!name || !(q->names[index] = db_string(name))) return hl_db_fail(q, "cannot read column name");
    return true;
}

const char *hl_db_error(void) { return hilen_thread_error(); }

DbPool hl_db_new(const DbDriver *driver, const char *url, int64_t limit, int64_t timeout) {
    if (limit < 1 || limit > 65535 || timeout < 0 || timeout > INT_MAX) return NULL;
    DbCorePool *p = hilen_storage(1, sizeof(DbCorePool) + limit * sizeof(void *));
    if (!p) return NULL;
    p->url = db_string(url);
    if (!p->url) { hilen_drop_storage(p); return NULL; }
    p->refs = 1;
    p->driver = driver;
    p->limit = limit;
    p->timeout = timeout;
    p->lock = hilen_monitor_new();
    return p;
}

void hl_pool_retain(DbPool pool) { atomic_fetch_add(&((DbCorePool *)pool)->refs, 1); }

void hl_pool_drop(DbPool pool) {
    DbCorePool *p = pool;
    if (atomic_fetch_sub(&p->refs, 1) != 1) return;
    while (p->idle) p->driver->disconnect(p->connections[--p->idle]);
    hilen_monitor_drop(p->lock);
    hilen_drop_storage(p->url);
    hilen_drop_storage(p);
}

DbSession hl_acquire(DbPool pool) {
    DbCorePool *p = pool;
    DbCoreSession *s = hilen_storage(1, sizeof(DbCoreSession));
    if (!s) { hilen_set_thread_error("cannot allocate session"); return NULL; }
    int64_t end = hilen_monitor_deadline(p->timeout);
    hilen_monitor_lock(p->lock);
    while (!p->idle && p->opened == p->limit) {
        if (!hilen_monitor_wait(p->lock, end) && !p->idle && p->opened == p->limit) {
            hilen_monitor_unlock(p->lock);
            hilen_set_thread_error("database pool timeout");
            hilen_drop_storage(s);
            return NULL;
        }
    }
    if (p->idle) s->connection = p->connections[--p->idle];
    else p->opened++;
    hilen_monitor_unlock(p->lock);
    if (s->connection && !p->driver->healthy(s->connection)) {
        p->driver->disconnect(s->connection);
        s->connection = NULL;
    }
    if (!s->connection) s->connection = p->driver->connect(p->url);
    if (!s->connection) {
        hilen_monitor_lock(p->lock);
        p->opened--;
        hilen_monitor_signal(p->lock);
        hilen_monitor_unlock(p->lock);
        hilen_drop_storage(s);
        return NULL;
    }
    s->pool = p;
    s->refs = 1;
    atomic_fetch_add(&p->refs, 1);
    s->gate = hl_semaphore(1);
    return s;
}

void hl_retain(DbSession session) { atomic_fetch_add(&((DbCoreSession *)session)->refs, 1); }

void hl_release(DbSession session) {
    DbCoreSession *s = session;
    if (atomic_fetch_sub(&s->refs, 1) != 1) return;
    DbCorePool *p = s->pool;
    bool reuse = p->driver->reset(s->connection);
    if (!reuse) p->driver->disconnect(s->connection);
    hilen_monitor_lock(p->lock);
    if (reuse) p->connections[p->idle++] = s->connection;
    else p->opened--;
    hilen_monitor_signal(p->lock);
    hilen_monitor_unlock(p->lock);
    hl_gate_drop(s->gate);
    hilen_drop_storage(s);
    hl_pool_drop(p);
}

void hl_query_drop(DbQuery query) {
    DbCoreQuery *q = query;
    for (int i = 0; i < q->request.bound; i++) hilen_drop_storage(q->request.params[i].data);
    for (int i = 0; i < q->request.columns; i++) hilen_drop_storage(q->request.names[i]);
    for (size_t i = 0; i < q->request.rows * q->request.columns; i++) hilen_drop_storage(q->request.cells[i].data);
    hilen_drop_storage(q->request.cells);
    hilen_drop_storage(q->request.names);
    hilen_drop_storage(q->request.params);
    hilen_drop_storage(q->request.sql);
    hilen_drop_storage(q->request.error);
    hl_release(q->session);
    hilen_drop_storage(q);
}

DbQuery hl_query(DbSession session, const char *sql, int64_t count) {
    if (count < 0 || count > 65535) return NULL;
    DbCoreQuery *q = hilen_storage(1, sizeof(DbCoreQuery));
    if (!q) return NULL;
    q->session = session;
    q->request.connection = q->session->connection;
    atomic_fetch_add(&q->session->refs, 1);
    q->request.sql = db_string(sql);
    q->request.count = count;
    if (count) q->request.params = hilen_storage(count, sizeof(DbCell));
    if (!q->request.sql || (count && !q->request.params)) { hl_query_drop(q); return NULL; }
    return q;
}

DbQuery hl_query_script(DbSession session, const char *sql) {
    DbCoreQuery *q = hl_query(session, sql, 0);
    if (q) q->request.script = true;
    return q;
}

bool hl_bind(DbQuery query, int32_t type, const uint8_t *bytes, size_t length) {
    DbCoreQuery *q = query;
    if (q->request.bound >= q->request.count || type < DB_NIL || type > DB_PG_UUIDS) return false;
    if (length && !bytes) return false;
    if (type != DB_BYTES) {
        for (size_t i = 0; i < length; i++) if (!bytes[i]) return false;
    }
    if (!hl_db_assign(&q->request.params[q->request.bound], type, bytes, length)) return false;
    q->request.bound++;
    return true;
}

static HILEN_CALL void run_query(void *arg) {
    DbCoreQuery *q = arg;
    if (!atomic_load(&q->request.cancelled)) q->session->pool->driver->query(&q->request);
}

static HILEN_CALL void interrupt_query(void *arg) {
    DbCoreQuery *q = arg;
    atomic_store(&q->request.cancelled, true);
    q->session->pool->driver->interrupt(q->session->connection);
}

bool hl_execute(DbQuery query, bool background) {
    DbCoreQuery *q = query;
    if (q->request.bound != q->request.count || q->started) return false;
    q->started = true;
    HilenSlot slot = hl_permit(q->session->gate, true);
    if (!slot) return false;
    bool ok = !hilen_task_cancelled();
    if (ok && background) {
        ok = hilen_run_blocking(run_query, interrupt_query, q);
    } else if (ok) {
        run_query(q);
    }
    hl_slot_drop(slot);
    return ok && !q->request.cancelled;
}

const char *hl_failure(DbQuery query) { return ((DbCoreQuery *)query)->request.error; }
int64_t hl_rows(DbQuery query) { return ((DbCoreQuery *)query)->request.rows; }
int64_t hl_columns(DbQuery query) { return ((DbCoreQuery *)query)->request.columns; }
const char *hl_name(DbQuery query, int64_t col) { return ((DbCoreQuery *)query)->request.names[col]; }
static DbCell *db_at(DbCoreQuery *q, int64_t row, int64_t col) { return &q->request.cells[row * q->request.columns + col]; }
int32_t hl_kind(DbQuery query, int64_t row, int64_t col) { return db_at(query, row, col)->kind; }
int64_t hl_size(DbQuery query, int64_t row, int64_t col) { return db_at(query, row, col)->size; }
bool hl_copy(DbQuery query, int64_t row, int64_t col, uint8_t *data, size_t length) {
    DbCell *cell = db_at(query, row, col);
    if (length != cell->size) return false;
    if (length) __builtin_memcpy(data, cell->data, length);
    return true;
}
