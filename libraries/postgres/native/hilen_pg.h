#ifndef HILEN_PG_H
#define HILEN_PG_H
#include <stdint.h>
#include <stddef.h>

typedef void* PgHandle;
bool pg_nonce(uint8_t* out, size_t size);
bool pg_backend_key(PgHandle link, const uint8_t* key, size_t size);
bool pg_verify(const uint8_t* expected, size_t length, const uint8_t* actual, size_t size);
const char* pg_url(PgHandle link);
bool pg_socket(PgHandle link, const char* host, int64_t port, double seconds);
bool pg_secure(PgHandle link, const char* host, const char* trust, bool prefer);
bool pg_read(PgHandle link, uint8_t* data, size_t count);
bool pg_write(PgHandle link, const uint8_t* data, size_t count);
void pg_error(PgHandle link, const char* message);
void pg_ready(PgHandle link, uint8_t state);
const char* pg_sql(PgHandle link);
bool pg_script(PgHandle link);
int64_t pg_count(PgHandle link);
int32_t pg_kind(PgHandle link, int64_t index);
int64_t pg_length(PgHandle link, int64_t index);
void pg_copy(PgHandle link, int64_t index, uint8_t* out, size_t size);
bool pg_columns(PgHandle link, int64_t count);
bool pg_name(PgHandle link, int64_t index, const char* name);
bool pg_row(PgHandle link);
bool pg_value(PgHandle link, int64_t index, int32_t kind, const uint8_t* bytes, size_t size);
#endif
