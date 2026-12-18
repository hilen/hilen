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

#include <openssl/ec.h>
#include <openssl/hmac.h>
#include <openssl/pem.h>
#include <string.h>

bool hl_digest(int32_t bits, bool keyed, const uint8_t *key, size_t length,
               const uint8_t *data, size_t count, uint8_t *out, size_t size) {
    const EVP_MD *md = bits == 160 ? EVP_sha1() : bits == 256 ? EVP_sha256() :
                       bits == 384 ? EVP_sha384() : bits == 512 ? EVP_sha512() : NULL;
    if (!md || length > INT_MAX || size != (size_t)EVP_MD_get_size(md)) return false;
    unsigned n = 0;
    if (keyed) return HMAC(md, key ? key : (const uint8_t *)"", (int)length, data, count, out, &n) && n == size;
    return EVP_Digest(data, count, out, &n, md, NULL) == 1 && n == size;
}

static int no_password(char *buf, int size, int rw, void *arg) { return 0; }

static EVP_PKEY *p256_key(const uint8_t *pem, size_t len, bool signing) {
    if (!len || len > INT_MAX) return NULL;
    BIO *bio = BIO_new_mem_buf(pem, (int)len);
    if (!bio) return NULL;
    EVP_PKEY *key = signing ? PEM_read_bio_PrivateKey(bio, NULL, no_password, NULL)
                            : PEM_read_bio_PUBKEY(bio, NULL, no_password, NULL);
    BIO_free(bio);
    char group[80];
    if (!key || !EVP_PKEY_is_a(key, "EC") ||
        !EVP_PKEY_get_group_name(key, group, sizeof group, NULL) ||
        OBJ_txt2nid(group) != NID_X9_62_prime256v1) {
        EVP_PKEY_free(key);
        return NULL;
    }
    return key;
}

bool hl_p256_sign(const uint8_t *pem, size_t len, const uint8_t *data, size_t count,
                  uint8_t *out, size_t size) {
    if (size != 64) return false;
    EVP_PKEY *key = p256_key(pem, len, true);
    EVP_MD_CTX *ctx = EVP_MD_CTX_new();
    unsigned char der[80];
    size_t n = sizeof der;
    const unsigned char *p = der;
    ECDSA_SIG *sig = NULL;
    bool ok = key && ctx && EVP_DigestSignInit(ctx, NULL, EVP_sha256(), NULL, key) == 1 &&
              EVP_DigestSign(ctx, der, &n, data, count) == 1 &&
              (sig = d2i_ECDSA_SIG(NULL, &p, n)) &&
              BN_bn2binpad(ECDSA_SIG_get0_r(sig), out, 32) == 32 &&
              BN_bn2binpad(ECDSA_SIG_get0_s(sig), out + 32, 32) == 32;
    ECDSA_SIG_free(sig);
    EVP_MD_CTX_free(ctx);
    EVP_PKEY_free(key);
    return ok;
}

int32_t hl_p256_verify(const uint8_t *pem, size_t len, const uint8_t *data, size_t count,
                       const uint8_t *bytes, size_t size) {
    if (size != 64) return 0;
    EVP_PKEY *key = p256_key(pem, len, false);
    EVP_MD_CTX *ctx = EVP_MD_CTX_new();
    ECDSA_SIG *sig = ECDSA_SIG_new();
    BIGNUM *r = BN_bin2bn(bytes, 32, NULL), *s = BN_bin2bn(bytes + 32, 32, NULL);
    int status = -1;
    if (sig && r && s && ECDSA_SIG_set0(sig, r, s)) {
        unsigned char *der = NULL;
        int n = i2d_ECDSA_SIG(sig, &der);
        if (key && ctx && n > 0 && EVP_DigestVerifyInit(ctx, NULL, EVP_sha256(), NULL, key) == 1)
            status = EVP_DigestVerify(ctx, der, n, data, count);
        OPENSSL_free(der);
    } else {
        BN_free(r);
        BN_free(s);
    }
    ECDSA_SIG_free(sig);
    EVP_MD_CTX_free(ctx);
    EVP_PKEY_free(key);
    return status;
}

bool hl_legacy_des(const uint8_t *key, size_t keys, const uint8_t *iv, size_t ivs,
                   const uint8_t *data, size_t count, bool encrypt, uint8_t *out, size_t capacity) {
    if (keys != 24 || ivs != 8 || !count || count % 8 || count > INT_MAX || capacity < count + 8) return false;
    EVP_CIPHER_CTX *ctx = EVP_CIPHER_CTX_new();
    int n = 0, tail = 0;
    bool ok = ctx && EVP_CipherInit_ex(ctx, EVP_des_ede3_cbc(), NULL, key, iv, encrypt) == 1 &&
        EVP_CIPHER_CTX_set_padding(ctx, 0) == 1 &&
        EVP_CipherUpdate(ctx, out, &n, data, (int)count) == 1 &&
        EVP_CipherFinal_ex(ctx, out + n, &tail) == 1 && (size_t)(n + tail) == count;
    EVP_CIPHER_CTX_free(ctx);
    return ok;
}
