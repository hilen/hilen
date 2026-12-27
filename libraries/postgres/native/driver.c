#include "../std/hilen_net.h"
#include "../std/hilen_sync.h"
#include "../std/memory.h"
#include "../std/time.h"
#include "../std/storage.h"

bool pg_nonce(uint8_t *out, size_t size) {
    return size == 18 && hl_disk_random((char *)out, 18) == 18;
}

bool pg_verify(const uint8_t *expected, size_t length, const uint8_t *actual, size_t size) {
    if (length != 32 || size != 32) return false;
    volatile uint8_t diff = 0;
    for (size_t i = 0; i < size; i++) diff |= expected[i] ^ actual[i];
    return diff == 0;
}

typedef struct PgLink {
    HilenSocket *socket;
    TlsClient tls;
    const char *url;
    DbRequest *request;
    DbCell *row;
    double deadline;
    uint8_t state;
    uint8_t backend_key[8];
    bool has_key;
    int64_t port;
    char endpoint[256];
    int start, end;
    uint8_t buffer[8192];
} PgLink;

bool pg_backend_key(PgHandle link, const uint8_t *key, size_t size) {
    PgLink *p = link;
    if (size != 8 || p->has_key) return false;
    __builtin_memcpy(p->backend_key, key, size);
    p->has_key = true;
    return true;
}

const char *pg_url(PgHandle link) { return ((PgLink *)link)->url; }
const char *pg_sql(PgHandle link) { return ((PgLink *)link)->request->sql; }
bool pg_script(PgHandle link) { return ((PgLink *)link)->request->script; }
int64_t pg_count(PgHandle link) { return ((PgLink *)link)->request->count; }
int32_t pg_kind(PgHandle link, int64_t i) { return ((PgLink *)link)->request->params[i].kind; }
int64_t pg_length(PgHandle link, int64_t i) { return ((PgLink *)link)->request->params[i].size; }

void pg_copy(PgHandle link, int64_t i, uint8_t *out, size_t size) {
    DbCell *c = &((PgLink *)link)->request->params[i];
    if (size && size == c->size) __builtin_memcpy(out, c->data, size);
}

bool pg_columns(PgHandle link, int64_t count) {
    DbRequest *q = ((PgLink *)link)->request;
    return !q || (!q->columns && hl_db_columns(q, count));
}

bool pg_name(PgHandle link, int64_t index, const char *name) {
    DbRequest *q = ((PgLink *)link)->request;
    return !q || (index >= 0 && index < q->columns && hl_db_column_name(q, index, name));
}

bool pg_row(PgHandle link) {
    PgLink *p = link;
    if (!p->request) return true;
    p->row = hl_db_next_row(p->request);
    return p->row != NULL;
}

bool pg_value(PgHandle link, int64_t index, int32_t kind, const uint8_t *data, size_t size) {
    PgLink *p = link;
    return !p->request || (p->row && index >= 0 && index < p->request->columns &&
        hl_db_assign(p->row + index, kind, data, size));
}

void pg_error(PgHandle link, const char *message) {
    PgLink *p = link;
    if (p->request) hl_db_fail(p->request, message);
    else hilen_set_thread_error(message);
}

void pg_ready(PgHandle link, uint8_t state) {
    ((PgLink *)link)->state = state;
}

static double pg_seconds(PgLink *p) {
    return p->deadline ? p->deadline - hilen_clock() : __builtin_inf();
}

static bool pg_upgrade(PgLink *p, const char *host, const char *trust, TlsClient original, bool prefer) {
    const uint8_t request[] = {0, 0, 0, 8, 4, 210, 22, 47};
    uint8_t reply;
    if (!pg_write(p, request, sizeof request) || !pg_read(p, &reply, 1) ||
        p->start != p->end) return false;
    if (reply == 'N') return prefer;
    if (reply != 'S') return false;
    int fd = tcp_fd(p->socket);
    p->tls = original ? hl_tls_reconnect(original, fd) : hl_tls_connect(fd, host, trust);
    double left = pg_seconds(p);
    return p->tls && left > 0 && !hl_handshake(p->tls, left);
}

bool pg_secure(PgHandle link, const char *host, const char *trust, bool prefer) {
    return pg_upgrade(link, host, trust, NULL, prefer);
}

static void pg_cancel_request(PgLink *p) {
    if (p->has_key) {
        // The cancellation channel must reach the same server as the query.
        PgLink cancel = {};
        if (pg_socket(&cancel, p->endpoint, p->port, 1.0) &&
            (!p->tls || pg_upgrade(&cancel, NULL, NULL, p->tls, false))) {
            uint8_t packet[16] = {0, 0, 0, 16, 4, 210, 22, 46};
            __builtin_memcpy(packet + 8, p->backend_key, 8);
            pg_write(&cancel, packet, sizeof(packet));
        }
        if (cancel.tls) hl_tls_close(cancel.tls);
        if (cancel.socket) tcp_release(cancel.socket);
    }
}

static void pg_interrupt(void *arg) {
    PgLink *p = arg;
    tcp_cancel(p->socket);
}

static bool pg_wait(PgLink *p, bool writing) {
    double left = pg_seconds(p);
    return left > 0 && !tcp_stopped(p->socket) && hilen_net_wait(tcp_fd(p->socket), writing, left) > 0;
}

bool pg_socket(PgHandle link, const char *host, int64_t port, double seconds) {
    PgLink *p = link;
    size_t n = __builtin_strlen(host);
    if (n >= sizeof(p->endpoint)) return false;
    __builtin_memcpy(p->endpoint, host, n + 1);
    p->port = port;
    p->deadline = hilen_clock() + seconds;
    if (host[0] == '/') {
        p->socket = hl_unix_open(host, false);
        return p->socket != NULL;
    }
    p->socket = tcp_open(host, port, false);
    if (!p->socket) {
        void *lookup = hl_net_lookup(host, 0);
        if (!lookup) return false;
        const char *ip;
        do {
            ip = hl_net_lookup_poll(lookup, p->deadline - hilen_clock());
        } while (ip && !*ip && hilen_clock() < p->deadline);
        if (ip && *ip && __builtin_strlen(ip) < sizeof(p->endpoint)) {
            __builtin_memcpy(p->endpoint, ip, __builtin_strlen(ip) + 1);
            p->socket = tcp_open(ip, port, false);
        }
        hl_net_lookup_drop(lookup);
    }
    return p->socket && pg_wait(p, true) && tcp_ready(p->socket) > 0;
}

bool pg_read(PgHandle link, uint8_t *data, size_t count) {
    PgLink *p = link;
    while (count) {
        if (p->start == p->end) {
            if (tcp_stopped(p->socket) || pg_seconds(p) <= 0) return false;
            if (!p->tls && !pg_wait(p, false)) return false;
            int64_t n = p->tls ? hl_tls_read_into(p->tls, p->buffer, sizeof p->buffer, pg_seconds(p))
                               : tcp_read_buffer(tcp_fd(p->socket), p->buffer, sizeof p->buffer);
            if (n <= 0) return false;
            p->start = 0;
            p->end = n;
        }
        size_t n = p->end - p->start;
        if (n > count) n = count;
        __builtin_memcpy(data, p->buffer + p->start, n);
        p->start += n;
        data += n;
        count -= n;
    }
    return true;
}

bool pg_write(PgHandle link, const uint8_t *data, size_t count) {
    PgLink *p = link;
    if (p->tls) {
        double left = pg_seconds(p);
        return left > 0 && !tcp_stopped(p->socket) && !hl_tls_write_bytes(p->tls, data, count, left);
    }
    size_t offset = 0;
    while (offset < count) {
        if (!pg_wait(p, true)) return false;
        int64_t n = tcp_send_buffer(tcp_fd(p->socket), data, count, offset);
        if (n <= 0) return false;
        offset += n;
    }
    return true;
}

static void pg_disconnect(void *arg) {
    PgLink *p = arg;
    if (p->tls) hl_tls_close(p->tls);
    if (p->socket) tcp_release(p->socket);
    hilen_drop_storage(p);
}

static void *pg_connect(const char *url) {
    PgLink *p = hilen_storage(1, sizeof(PgLink));
    if (!p) {
        hilen_set_thread_error("cannot allocate PostgreSQL connection");
        return NULL;
    }
    p->url = url;
    if (!hilen_fn_postgres_startup(p)) {
        pg_disconnect(p);
        return NULL;
    }
    p->deadline = 0;
    return p;
}

static bool pg_maintenance(PgLink *p, int32_t action) {
    if (!p->state || tcp_stopped(p->socket)) return false;
    p->state = 0;
    p->deadline = hilen_clock() + 5.0;
    bool ok = hilen_fn_postgres_maintenance(p, action);
    p->deadline = 0;
    return ok && p->state == 'I';
}

static bool pg_healthy(void *arg) { return pg_maintenance(arg, 0); }

static bool pg_reset(void *arg) {
    PgLink *p = arg;
    if (p->state != 'I' && !pg_maintenance(p, 1)) return false;
    return pg_maintenance(p, 2);
}

static void pg_query(DbRequest *q) {
    PgLink *p = q->connection;
    if (!p->state) {
        hl_db_fail(q, "PostgreSQL connection closed");
        return;
    }
    p->request = q;
    p->row = NULL;
    p->state = 0;
    hilen_fn_postgres_exchange(p);
    if (q->cancelled && !p->state) pg_cancel_request(p);
    p->request = NULL;
    p->row = NULL;
}

DbPool hl_postgres_pool(const char *url, int64_t limit, int64_t timeout) {
    static const DbDriver driver = {pg_connect, pg_disconnect, pg_healthy, pg_reset, pg_query, pg_interrupt};
    return hl_db_new(&driver, url, limit, timeout);
}
