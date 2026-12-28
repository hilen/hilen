#ifndef HILEN_TLS_H
#define HILEN_TLS_H
#include <stdint.h>
#include <stddef.h>
#include <stdbool.h>

typedef void* TlsSettings;
typedef void* TlsClient;

TlsSettings hl_tls_load(const char* cert, const char* key);
void hl_tls_retain(TlsSettings settings);
void hl_tls_release(TlsSettings settings);
TlsClient hl_tls_accept(TlsSettings settings, int32_t fd);
TlsClient hl_tls_connect(int32_t fd, const char* host, const char* trust);
TlsClient hl_tls_reconnect(TlsClient original, int32_t fd);
int64_t hl_tls_read_into(TlsClient client, uint8_t* data, size_t count, double seconds);
int64_t hl_tls_try_read_into(TlsClient client, uint8_t* data, size_t count);
int32_t hl_tls_descriptor(TlsClient client);
int32_t hl_tls_write_bytes(TlsClient client, const uint8_t* data, size_t count, double seconds);
void hl_tls_clone(TlsClient client);
void hl_tls_close(TlsClient client);
void hl_tls_begin(TlsClient client);
char* hl_tls_read(TlsClient client);
int32_t hl_tls_write(TlsClient client, const char* data);
char* hl_tls_error(void);
void hl_tls_free(char* text);

typedef void* TlsOutbound;

int32_t hl_outbound_handshake(TlsOutbound handle, double seconds);
int32_t hl_handshake(TlsClient client, double seconds);
TlsOutbound hl_outbound(int32_t fd, const char* host, const char* trust, const char* request);
TlsOutbound hl_reuse(const char* host, int64_t port, const char* trust, const char* request);
void hl_close_idle(const char* host, int64_t port, const char* trust);
void hl_recycle(TlsOutbound handle);
int64_t hl_outbound_poll_into(TlsOutbound handle, uint8_t* data, size_t count, double seconds);
char* hl_outbound_poll(TlsOutbound handle, double seconds);
bool hl_outbound_eof(TlsOutbound handle);
void hl_outbound_drop(TlsOutbound handle);
#endif
