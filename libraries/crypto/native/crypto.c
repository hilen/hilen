#include "hilen_crypto.h"
#include <limits.h>
#include <openssl/evp.h>
#include <openssl/rand.h>

HashState hl_sha_start(void) {
    EVP_MD_CTX *ctx = EVP_MD_CTX_new();
    if (ctx && EVP_DigestInit_ex(ctx, EVP_sha256(), NULL) == 1) return ctx;
    EVP_MD_CTX_free(ctx);
    return NULL;
}

void hl_sha_free(HashState state) {
    EVP_MD_CTX_free(state);
}

bool hl_sha_update(HashState state, const uint8_t *bytes, size_t count) {
    return !count || EVP_DigestUpdate(state, bytes, count) == 1;
}

bool hl_sha_finish(HashState state, uint8_t *out, size_t size) {
    if (size != 32) return false;
    EVP_MD_CTX *copy = EVP_MD_CTX_new();
    unsigned length = 0;
    bool ok = copy && EVP_MD_CTX_copy_ex(copy, state) == 1 &&
              EVP_DigestFinal_ex(copy, out, &length) == 1 && length == size;
    EVP_MD_CTX_free(copy);
    return ok;
}

bool hl_secure_bytes(uint8_t *out, size_t size) {
    return !size || RAND_bytes_ex(NULL, out, size, 0) == 1;
}

bool hl_ed_public(const uint8_t *seed, size_t count, uint8_t *out, size_t size) {
    if (count != 32 || size != 32) return false;
    EVP_PKEY *key = EVP_PKEY_new_raw_private_key(EVP_PKEY_ED25519, NULL, seed, count);
    bool ok = key && EVP_PKEY_get_raw_public_key(key, out, &size) == 1 && size == 32;
    EVP_PKEY_free(key);
    return ok;
}

bool hl_ed_sign(const uint8_t *seed, size_t count, const uint8_t *message, size_t length,
                uint8_t *out, size_t size) {
    if (count != 32 || size != 64) return false;
    EVP_PKEY *key = EVP_PKEY_new_raw_private_key(EVP_PKEY_ED25519, NULL, seed, count);
    EVP_MD_CTX *ctx = EVP_MD_CTX_new();
    bool ok = key && ctx && EVP_DigestSignInit(ctx, NULL, NULL, NULL, key) == 1 &&
              EVP_DigestSign(ctx, out, &size, length ? message : (const uint8_t *)"", length) == 1 &&
              size == 64;
    EVP_MD_CTX_free(ctx);
    EVP_PKEY_free(key);
    return ok;
}

int32_t hl_ed_verify(const uint8_t *key, size_t count, const uint8_t *data, size_t length,
                     const uint8_t *sig, size_t size) {
    if (count != 32 || size != 64) return 0;
    EVP_PKEY *pub = EVP_PKEY_new_raw_public_key(EVP_PKEY_ED25519, NULL, key, count);
    EVP_MD_CTX *ctx = EVP_MD_CTX_new();
    int result = -1;
    if (pub && ctx && EVP_DigestVerifyInit(ctx, NULL, NULL, NULL, pub) == 1)
        result = EVP_DigestVerify(ctx, sig, size, length ? data : (const uint8_t *)"", length);
    EVP_MD_CTX_free(ctx);
    EVP_PKEY_free(pub);
    return result;
}

bool hl_encode64(const uint8_t *data, size_t count, uint8_t *out, size_t size) {
    if (count > INT_MAX / 4 * 3 || size != 4 * ((count + 2) / 3) + 1) return false;
    return !count || EVP_EncodeBlock(out, data, (int)count) == (int)size - 1;
}

int64_t hl_decode64(const uint8_t *data, size_t count, uint8_t *out, size_t size) {
    if (!count) return 0;
    if (count > INT_MAX || count % 4 || size != count / 4 * 3) return -1;
    int n = EVP_DecodeBlock(out, data, (int)count);
    if (n <= 0) return -1;
    return n - (data[count - 1] == '=') - (data[count - 2] == '=');
}
