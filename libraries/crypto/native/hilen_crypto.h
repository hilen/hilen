#ifndef HILEN_CRYPTO_H
#define HILEN_CRYPTO_H
#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

typedef void *HashState;
HashState hl_sha_start(void);
void hl_sha_free(HashState state);
bool hl_sha_update(HashState state, const uint8_t *bytes, size_t count);
bool hl_sha_finish(HashState state, uint8_t *out, size_t size);
bool hl_secure_bytes(uint8_t *out, size_t size);
bool hl_ed_public(const uint8_t *seed, size_t count, uint8_t *out, size_t size);
bool hl_ed_sign(const uint8_t *seed, size_t count, const uint8_t *message, size_t length, uint8_t *out, size_t size);
int32_t hl_ed_verify(const uint8_t *key, size_t count, const uint8_t *data, size_t length, const uint8_t *sig, size_t size);
bool hl_encode64(const uint8_t *data, size_t count, uint8_t *out, size_t size);
int64_t hl_decode64(const uint8_t *data, size_t count, uint8_t *out, size_t size);
bool hl_digest(int32_t bits, bool keyed, const uint8_t *key, size_t length, const uint8_t *data, size_t count, uint8_t *out, size_t size);
bool hl_p256_sign(const uint8_t *pem, size_t len, const uint8_t *data, size_t count, uint8_t *out, size_t size);
int32_t hl_p256_verify(const uint8_t *pem, size_t len, const uint8_t *data, size_t count, const uint8_t *bytes, size_t size);
bool hl_legacy_des(const uint8_t *key, size_t keys, const uint8_t *iv, size_t ivs,
                   const uint8_t *data, size_t count, bool encrypt, uint8_t *out, size_t capacity);
#endif
