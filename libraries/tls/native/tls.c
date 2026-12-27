struct tm *mbedtls_platform_gmtime_r(const int64_t *seconds, struct tm *out) {
    int32_t parts[6];
    if (!hl_utc_parts(*seconds, parts)) return NULL;
    *out = (struct tm){ parts[0], parts[1], parts[2], parts[3], parts[4], parts[5] };
    return out;
}

int64_t mbedtls_ms_time(void) { return (int64_t)(hilen_clock() * 1000); }

void mbedtls_platform_zeroize(void *data, size_t size) {
    volatile uint8_t *p = data;
    while (size--) *p++ = 0;
}

static int tls_random(void *unused, uint8_t *data, size_t size) {
    return size <= INT_MAX && hl_disk_random((char *)data, (int)size) == (int)size ? 0 : MBEDTLS_ERR_SSL_INTERNAL_ERROR;
}

psa_status_t mbedtls_psa_external_get_random(mbedtls_psa_external_random_context_t *context,
                                             uint8_t *data, size_t size, size_t *written) {
    *written = 0;
    if (tls_random(NULL, data, size)) return PSA_ERROR_INSUFFICIENT_ENTROPY;
    *written = size;
    return PSA_SUCCESS;
}

static void tls_mutex_init(void **mutex) { *mutex = hl_native_mutex(0); }
static void tls_mutex_free(void **mutex) { if (*mutex) hl_native_mutex_free(*mutex); }
static int tls_mutex_lock(void **mutex) {
    if (!*mutex) return MBEDTLS_ERR_THREADING_MUTEX_ERROR;
    hl_native_mutex_enter(*mutex);
    return 0;
}

static int tls_mutex_unlock(void **mutex) {
    if (!*mutex) return MBEDTLS_ERR_THREADING_MUTEX_ERROR;
    hl_native_mutex_leave(*mutex);
    return 0;
}

static _Atomic(void *) tls_gate;
static void *tls_lock(void) {
    void *gate = atomic_load(&tls_gate);
    if (!gate) {
        void *fresh = hl_native_mutex(0);
        if (!fresh) return NULL;
        if (atomic_compare_exchange_strong(&tls_gate, &gate, fresh)) gate = fresh;
        else hl_native_mutex_free(fresh);
    }
    hl_native_mutex_enter(gate);
    return gate;
}

static bool tls_init(void) {
    static bool ready;
    void *gate = tls_lock();
    if (!gate) return false;
    if (!ready) {
        mbedtls_threading_set_alt(tls_mutex_init, tls_mutex_free, tls_mutex_lock, tls_mutex_unlock);
        ready = psa_crypto_init() == PSA_SUCCESS;
        if (ready) {
            mbedtls_ssl_list_ciphersuites();
            mbedtls_cipher_list();
        } else mbedtls_threading_free_alt();
    }
    hl_native_mutex_leave(gate);
    return ready;
}

static void *tls_failed(const char *reason) {
    hilen_set_thread_error(reason);
    return NULL;
}

static char *tls_copy(const char *text, size_t size) {
    char *result = hl_alloc(size + 1);
    if (!result) return tls_failed("out of memory");
    memcpy(result, text, size);
    result[size] = 0;
    return result;
}

static char *tls_dup(const char *text) { return tls_copy(text, strlen(text)); }
char *hl_tls_error(void) { return tls_dup(hilen_thread_error()); }
void hl_tls_free(char *text) { hl_free(text); }

typedef struct TlsContext {
    atomic_int refs;
    mbedtls_ssl_config config;
    mbedtls_x509_crt cert;
    mbedtls_pk_context key;
    bool system_trust;
} TlsContext;

typedef struct TlsChannel {
    atomic_int refs;
    TlsContext *ctx;
    mbedtls_ssl_context ssl;
    HilenSocket *socket;
    double end;
    bool eof, reusable, broken, ready;
    unsigned char partial[4];
    size_t held;
    char *host, *trust, *request;
    int port;
    size_t sent;
} TlsChannel;

void hl_tls_retain(TlsSettings settings) {
    TlsContext *ctx = settings;
    atomic_fetch_add(&ctx->refs, 1);
}

void hl_tls_release(TlsSettings settings) {
    TlsContext *ctx = settings;
    if (atomic_fetch_sub(&ctx->refs, 1) != 1) return;
    mbedtls_ssl_config_free(&ctx->config);
    mbedtls_x509_crt_free(&ctx->cert);
    mbedtls_pk_free(&ctx->key);
    hl_free(ctx);
}

static int tls_verify(void *unused, mbedtls_x509_crt *crt, int depth, uint32_t *flags) {
    if (!depth && !(crt->ext_types & MBEDTLS_X509_EXT_SUBJECT_ALT_NAME))
        *flags |= MBEDTLS_X509_BADCERT_CN_MISMATCH;
    return 0;
}

static bool tls_next_certificate(void **chain, const uint8_t **bytes, size_t *length) {
    mbedtls_x509_crt *crt = *chain;
    if (!crt) return false;
    *bytes = crt->raw.p;
    *length = crt->raw.len;
    *chain = crt->next;
    return true;
}

static int tls_verify_system(void *handle, mbedtls_x509_crt *crt, int depth, uint32_t *flags) {
    TlsChannel *s = handle;
    tls_verify(NULL, crt, depth, flags);
    if (!depth && !hl_net_verify_server(s->ssl.hostname, crt, tls_next_certificate))
        *flags |= MBEDTLS_X509_BADCERT_NOT_TRUSTED;
    else
        *flags &= ~MBEDTLS_X509_BADCERT_NOT_TRUSTED;
    return 0;
}

static TlsContext *tls_context(const char *cert, const char *key, bool http) {
    static const char *protocols[] = {"http/1.1", NULL};
    if (!tls_init()) return tls_failed("cannot initialize TLS");
    TlsContext *ctx = hl_alloc_zero(1, sizeof *ctx);
    if (!ctx) return tls_failed("out of memory");
    ctx->refs = 1;
    mbedtls_ssl_config_init(&ctx->config);
    mbedtls_x509_crt_init(&ctx->cert);
    mbedtls_pk_init(&ctx->key);
    int mode = key ? MBEDTLS_SSL_IS_SERVER : MBEDTLS_SSL_IS_CLIENT;
    if (mbedtls_ssl_config_defaults(&ctx->config, mode, MBEDTLS_SSL_TRANSPORT_STREAM, MBEDTLS_SSL_PRESET_DEFAULT))
        goto fail;
    mbedtls_ssl_conf_rng(&ctx->config, tls_random, NULL);
    if (http && mbedtls_ssl_conf_alpn_protocols(&ctx->config, protocols)) goto fail;
    ctx->system_trust = !key && !*cert && hl_net_use_system_trust();
    if (!ctx->system_trust) {
        char *roots = !key && !*cert ? hl_net_roots() : NULL;
        const char *pem = roots ? roots : cert;
        int status = mbedtls_x509_crt_parse(&ctx->cert, (const uint8_t *)pem, strlen(pem) + 1);
        hl_free(roots);
        if (status < 0 || (status && (key || *cert)) || !ctx->cert.raw.p) goto fail;
    }
    if (key) {
        if (mbedtls_pk_parse_key(&ctx->key, (const uint8_t *)key, strlen(key) + 1, NULL, 0, tls_random, NULL)) goto fail;
        if (mbedtls_pk_check_pair(&ctx->cert.pk, &ctx->key, tls_random, NULL)) {
            hl_tls_release(ctx);
            return tls_failed("key values mismatch");
        }
        if (mbedtls_ssl_conf_own_cert(&ctx->config, &ctx->cert, &ctx->key)) goto fail;
    } else {
        mbedtls_ssl_conf_authmode(&ctx->config, MBEDTLS_SSL_VERIFY_REQUIRED);
        mbedtls_ssl_conf_ca_chain(&ctx->config, &ctx->cert, NULL);
        mbedtls_ssl_conf_verify(&ctx->config, tls_verify, NULL);
    }
    return ctx;
fail:
    hl_tls_release(ctx);
    return tls_failed(key ? "invalid TLS certificate or private key" : "cannot load trusted certificates");
}

TlsSettings hl_tls_load(const char *cert, const char *key) { return tls_context(cert, key, true); }

static int tls_send(void *handle, const uint8_t *data, size_t size) {
    TlsChannel *s = handle;
    int64_t n = tcp_send_buffer(tcp_fd(s->socket), data, size, 0);
    if (n > 0) return (int)n;
    return n < 0 && hl_net_retry() ? MBEDTLS_ERR_SSL_WANT_WRITE : MBEDTLS_ERR_SSL_INTERNAL_ERROR;
}

static int tls_receive(void *handle, uint8_t *data, size_t size) {
    TlsChannel *s = handle;
    int64_t n = tcp_read_buffer(tcp_fd(s->socket), data, size);
    if (n >= 0) return (int)n;
    return hl_net_retry() ? MBEDTLS_ERR_SSL_WANT_READ : MBEDTLS_ERR_SSL_INTERNAL_ERROR;
}

static void tls_destroy(TlsChannel *s) {
    if (!s->broken && s->ready) mbedtls_ssl_close_notify(&s->ssl);
    mbedtls_ssl_free(&s->ssl);
    hl_tls_release(s->ctx);
    if (s->socket) tcp_release(s->socket);
    hl_free(s->host);
    hl_free(s->trust);
    hl_free(s->request);
    hl_free(s);
}

static TlsChannel *tls_stream(TlsContext *ctx, int fd) {
    TlsChannel *s = hl_alloc_zero(1, sizeof *s);
    if (!s) return tls_failed("out of memory");
    s->refs = 1;
    s->ctx = ctx;
    hl_tls_retain(ctx);
    s->socket = hl_net_duplicate(fd);
    mbedtls_ssl_init(&s->ssl);
    if (!s->socket || mbedtls_ssl_setup(&s->ssl, &ctx->config)) {
        tls_destroy(s);
        return tls_failed("cannot open TLS stream");
    }
    if (ctx->system_trust) mbedtls_ssl_set_verify(&s->ssl, tls_verify_system, s);
    mbedtls_ssl_set_bio(&s->ssl, s, tls_send, tls_receive, NULL);
    s->end = hilen_clock() + 10;
    return s;
}

TlsClient hl_tls_accept(TlsSettings settings, int32_t fd) { return tls_stream(settings, fd); }

void hl_tls_clone(TlsClient client) {
    TlsChannel *s = client;
    atomic_fetch_add(&s->refs, 1);
}

void hl_tls_close(TlsClient client) {
    TlsChannel *s = client;
    if (atomic_fetch_sub(&s->refs, 1) == 1) tls_destroy(s);
}

void hl_tls_begin(TlsClient client) { ((TlsChannel *)client)->end = hilen_clock() + 10; }

static bool tls_retry(TlsChannel *s, int result, bool reading) {
    if (result == MBEDTLS_ERR_SSL_WANT_READ || result == MBEDTLS_ERR_SSL_WANT_WRITE) {
        double seconds = s->end - hilen_clock();
        int n = seconds > 0 ? hilen_net_wait(tcp_fd(s->socket), result == MBEDTLS_ERR_SSL_WANT_WRITE, seconds) : 0;
        if (n == 1) return true;
        tls_failed(n ? "socket wait cancelled" : "socket timed out");
        if (reading && !n && result == MBEDTLS_ERR_SSL_WANT_READ) return false;
    } else if (result == MBEDTLS_ERR_SSL_PEER_CLOSE_NOTIFY && s->ready) {
        s->eof = true;
        tls_failed(s->held ? "incomplete UTF-8" : "connection closed");
        return false;
    } else {
        uint32_t flags = mbedtls_ssl_get_verify_result(&s->ssl);
        if (flags == UINT32_MAX) flags = 0;
        if (flags & MBEDTLS_X509_BADCERT_CN_MISMATCH) tls_failed("certificate not valid for name");
        else if (flags & MBEDTLS_X509_BADCERT_EXPIRED) tls_failed("certificate has expired");
        else if (flags & MBEDTLS_X509_BADCERT_NOT_TRUSTED) tls_failed("UnknownIssuer");
        else tls_failed(result == 0 ? "unexpected TLS end of stream" : "TLS operation failed");
    }
    s->broken = true;
    return false;
}

static int tls_handshake(TlsChannel *s) {
    if (s->broken || s->eof) return -1;
    while (!s->ready) {
        int result = mbedtls_ssl_handshake(&s->ssl);
        if (!result) s->ready = true;
        else if (!tls_retry(s, result, false)) return -1;
    }
    return 0;
}

int32_t hl_handshake(TlsClient client, double seconds) {
    TlsChannel *s = client;
    s->end = hilen_clock() + seconds;
    return tls_handshake(s);
}

int32_t hl_outbound_handshake(TlsOutbound handle, double seconds) { return hl_handshake(handle, seconds); }

static int send_buffer(TlsChannel *s, const char *data, size_t size, size_t *sent, bool once) {
    if (tls_handshake(s)) return -1;
    while (*sent < size) {
        int n = mbedtls_ssl_write(&s->ssl, (const uint8_t *)data + *sent, size - *sent);
        if (n > 0) *sent += n;
        else if (!tls_retry(s, n, false)) return -1;
        else if (once) return 0;
    }
    return 1;
}

int32_t hl_tls_write(TlsClient client, const char *data) {
    size_t sent = 0;
    return send_buffer(client, data, strlen(data), &sent, false) == 1 ? 0 : -1;
}

TlsClient hl_tls_connect(int32_t fd, const char *host, const char *trust) {
    if (!*host) return tls_failed("invalid server name");
    TlsContext *ctx = tls_context(trust, NULL, false);
    if (!ctx) return NULL;
    TlsChannel *s = tls_stream(ctx, fd);
    hl_tls_release(ctx);
    if (!s) return NULL;
    if (mbedtls_ssl_set_hostname(&s->ssl, host)) {
        tls_destroy(s);
        return tls_failed("invalid server name");
    }
    return s;
}

TlsClient hl_tls_reconnect(TlsClient original, int32_t fd) {
    TlsChannel *source = original;
    TlsChannel *s = tls_stream(source->ctx, fd);
    if (!s) return NULL;
    if (!source->ssl.hostname || mbedtls_ssl_set_hostname(&s->ssl, source->ssl.hostname)) {
        tls_destroy(s);
        return tls_failed("invalid server name");
    }
    return s;
}

int32_t hl_tls_write_bytes(TlsClient client, const uint8_t *data, size_t count, double seconds) {
    TlsChannel *s = client;
    s->end = hilen_clock() + seconds;
    size_t sent = 0;
    return send_buffer(s, (const char *)data, count, &sent, false) == 1 ? 0 : -1;
}

static int tls_read_step(TlsChannel *s, uint8_t *data, size_t count) {
    if (s->held) {
        size_t n = count < s->held ? count : s->held;
        memcpy(data, s->partial, n);
        s->held -= n;
        memmove(s->partial, s->partial + n, s->held);
        return (int)n;
    }
    return mbedtls_ssl_read(&s->ssl, data, count);
}

int64_t hl_tls_read_into(TlsClient client, uint8_t *data, size_t count, double seconds) {
    TlsChannel *s = client;
    if (!count || s->eof) return 0;
    if (s->held) return tls_read_step(s, data, count);
    if (hl_handshake(client, seconds)) return -1;
    for (;;) {
        int n = tls_read_step(s, data, count);
        if (n > 0) return n;
        if (!tls_retry(s, n, true)) return s->eof ? 0 : -1;
    }
}

int64_t hl_tls_try_read_into(TlsClient client, uint8_t *data, size_t count) {
    TlsChannel *s = client;
    if (!count || s->eof) return 0;
    if (s->broken || !s->ready) {
        tls_failed("TLS stream is not ready");
        return -1;
    }
    int n = tls_read_step(s, data, count);
    if (n > 0) return n;
    if (n == MBEDTLS_ERR_SSL_WANT_READ) return -2;
    if (n == MBEDTLS_ERR_SSL_WANT_WRITE) return -3;
    tls_retry(s, n, true);
    return s->eof ? 0 : -1;
}

int32_t hl_tls_descriptor(TlsClient client) {
    return tcp_fd(((TlsChannel *)client)->socket);
}

static int complete(const unsigned char *data, int size) {
    int i = 0;
    while (i < size) {
        unsigned char first = data[i];
        if (!first) return -1;
        if (first < 128) { i++; continue; }
        if (first < 194 || first > 244) return -1;
        int width = first < 224 ? 2 : first < 240 ? 3 : 4;
        for (int j = 1; j < width; j++) {
            if (i + j >= size) return i;
            unsigned char byte = data[i + j];
            if (byte < 128 || byte > 191) return -1;
            if (j == 1 && ((first == 224 && byte < 160) || (first == 237 && byte >= 160) ||
                           (first == 240 && byte < 144) || (first == 244 && byte >= 144))) return -1;
        }
        i += width;
    }
    return size;
}

static char *receive(TlsChannel *s, bool once) {
    unsigned char data[16385];
    if (s->eof && !s->held) return tls_dup("");
    for (;;) {
        memcpy(data, s->partial, s->held);
        if (tls_handshake(s)) return NULL;
        int n = mbedtls_ssl_read(&s->ssl, data + s->held, 16384 - s->held);
        if (n <= 0) {
            if (!tls_retry(s, n, true)) return s->eof && !s->held ? tls_dup("") : NULL;
            if (once) return tls_dup("");
            continue;
        }
        n += s->held;
        int end = complete(data, n);
        if (end < 0) return tls_failed("invalid UTF-8 or zero byte");
        s->held = n - end;
        memcpy(s->partial, data + end, s->held);
        if (end || once) return tls_copy((char *)data, end);
    }
}

char *hl_tls_read(TlsClient client) { return receive(client, false); }

TlsOutbound hl_outbound(int32_t fd, const char *host, const char *trust, const char *request) {
    if (!*host) return tls_failed("invalid server name");
    int port = hl_net_peer_port(fd);
    if (port < 0) return tls_failed("expected an IP peer");
    TlsContext *ctx = tls_context(trust, NULL, true);
    if (!ctx) return NULL;
    TlsChannel *s = tls_stream(ctx, fd);
    hl_tls_release(ctx);
    if (!s) return NULL;
    if (mbedtls_ssl_set_hostname(&s->ssl, host)) {
        tls_destroy(s);
        return tls_failed("invalid server name");
    }
    s->port = port;
    s->host = tls_dup(host);
    s->trust = tls_dup(trust);
    s->request = tls_dup(request);
    if (!s->host || !s->trust || !s->request) {
        tls_destroy(s);
        return NULL;
    }
    return s;
}
static int send_request(TlsChannel *s, double seconds) {
    s->end = hilen_clock() + seconds;
    return send_buffer(s, s->request, strlen(s->request), &s->sent, true);
}

int64_t hl_outbound_poll_into(TlsOutbound handle, uint8_t *data, size_t count, double seconds) {
    TlsChannel *s = handle;
    int status = send_request(s, seconds);
    if (status <= 0) return status;
    return hl_tls_read_into(s, data, count, s->end - hilen_clock());
}

char *hl_outbound_poll(TlsOutbound handle, double seconds) {
    TlsChannel *s = handle;
    int status = send_request(s, seconds);
    if (status < 0) return NULL;
    return status ? receive(s, true) : tls_dup("");
}

bool hl_outbound_eof(TlsOutbound handle) { return ((TlsChannel *)handle)->eof; }
void hl_recycle(TlsOutbound handle) { ((TlsChannel *)handle)->reusable = true; }

static TlsChannel *idle[16];
static int count;

static bool clean(TlsChannel *s) {
    return s->ready && !s->broken && !s->eof && !s->held && !mbedtls_ssl_check_pending(&s->ssl) &&
           hl_net_idle(tcp_fd(s->socket));
}
static TlsChannel *take(int index) {
    TlsChannel *s = idle[index];
    count--;
    memmove(idle + index, idle + index + 1, (count - index) * sizeof *idle);
    return s;
}

static bool matches(TlsChannel *s, const char *host, int64_t port, const char *trust) {
    return s->port == port && !strcmp(s->host, host) && !strcmp(s->trust, trust);
}

void hl_close_idle(const char *host, int64_t port, const char *trust) {
    void *gate = tls_lock();
    if (!gate) return;
    for (int i = count - 1; i >= 0; i--)
        if (matches(idle[i], host, port, trust)) tls_destroy(take(i));
    hl_native_mutex_leave(gate);
}

TlsOutbound hl_reuse(const char *host, int64_t port, const char *trust, const char *request) {
    TlsChannel *s = NULL;
    void *gate = tls_lock();
    if (!gate) return NULL;
    for (int i = count - 1; i >= 0; i--) {
        if (idle[i]->end <= hilen_clock() || !clean(idle[i])) tls_destroy(take(i));
        else if (!s && matches(idle[i], host, port, trust)) s = take(i);
    }
    hl_native_mutex_leave(gate);
    if (!s) return NULL;
    s->request = tls_dup(request);
    if (!s->request) { tls_destroy(s); return NULL; }
    s->reusable = false;
    s->sent = 0;
    return s;
}

void hl_outbound_drop(TlsOutbound handle) {
    TlsChannel *s = handle;
    if (!s->reusable || s->sent != strlen(s->request) || !clean(s)) {
        tls_destroy(s);
        return;
    }
    hl_free(s->request);
    s->request = NULL;
    s->end = hilen_clock() + 8;
    void *gate = tls_lock();
    if (!gate) {
        tls_destroy(s);
        return;
    }
    if (count == 16) tls_destroy(take(0));
    idle[count++] = s;
    hl_native_mutex_leave(gate);
}
