void mbedtls_platform_zeroize(void *data, size_t size) {
    crypto_wipe(data, size);
}

HashState hl_sha_start(void) {
    mbedtls_sha256_context *ctx = hl_alloc(sizeof *ctx);
    if (!ctx) return NULL;
    mbedtls_sha256_init(ctx);
    if (!mbedtls_sha256_starts(ctx, 0)) return ctx;
    hl_sha_free(ctx);
    return NULL;
}

void hl_sha_free(HashState state) {
    mbedtls_sha256_free(state);
    hl_free(state);
}

bool hl_sha_update(HashState state, const uint8_t *bytes, size_t count) {
    return !count || !mbedtls_sha256_update(state, bytes, count);
}

bool hl_sha_finish(HashState state, uint8_t *out, size_t size) {
    if (size != 32) return false;
    mbedtls_sha256_context copy;
    mbedtls_sha256_init(&copy);
    mbedtls_sha256_clone(&copy, state);
    int status = mbedtls_sha256_finish(&copy, out);
    mbedtls_sha256_free(&copy);
    return !status;
}

bool hl_secure_bytes(uint8_t *out, size_t size) {
    return !size || (size <= INT_MAX && hl_disk_random((char *)out, (int)size) == (int)size);
}

static int crypto_random(void *unused, uint8_t *out, size_t size) {
    return hl_secure_bytes(out, size) ? 0 : MBEDTLS_ERR_ECP_RANDOM_FAILED;
}

static void ed_key_pair(const uint8_t *seed, uint8_t *public_key, uint8_t *secret) {
    uint8_t copy[32];
    memcpy(copy, seed, sizeof copy);
    crypto_ed25519_key_pair(secret, public_key, copy);
}

bool hl_ed_public(const uint8_t *seed, size_t count, uint8_t *out, size_t size) {
    if (count != 32 || size != 32) return false;
    uint8_t secret[64];
    ed_key_pair(seed, out, secret);
    crypto_wipe(secret, sizeof secret);
    return true;
}

bool hl_ed_sign(const uint8_t *seed, size_t count, const uint8_t *message, size_t length,
                uint8_t *out, size_t size) {
    if (count != 32 || size != 64) return false;
    uint8_t secret[64], public_key[32];
    ed_key_pair(seed, public_key, secret);
    crypto_ed25519_sign(out, secret, length ? message : (const uint8_t *)"", length);
    crypto_wipe(secret, sizeof secret);
    return true;
}

int32_t hl_ed_verify(const uint8_t *key, size_t count, const uint8_t *data, size_t length,
                     const uint8_t *sig, size_t size) {
    return count == 32 && size == 64 &&
        !crypto_ed25519_check(sig, key, length ? data : (const uint8_t *)"", length);
}

bool hl_encode64(const uint8_t *data, size_t count, uint8_t *out, size_t size) {
    size_t written = 0;
    return size && !mbedtls_base64_encode(out, size, &written, data, count) && written == size - 1;
}

int64_t hl_decode64(const uint8_t *data, size_t count, uint8_t *out, size_t size) {
    if (!count) return 0;
    size_t written = 0;
    return mbedtls_base64_decode(out, size, &written, data, count) ? -1 : (int64_t)written;
}

bool hl_digest(int32_t bits, bool keyed, const uint8_t *key, size_t length,
               const uint8_t *data, size_t count, uint8_t *out, size_t size) {
    mbedtls_md_type_t type = bits == 160 ? MBEDTLS_MD_SHA1 : bits == 256 ? MBEDTLS_MD_SHA256 :
        bits == 384 ? MBEDTLS_MD_SHA384 : bits == 512 ? MBEDTLS_MD_SHA512 : MBEDTLS_MD_NONE;
    const mbedtls_md_info_t *md = mbedtls_md_info_from_type(type);
    if (!md || size != mbedtls_md_get_size(md)) return false;
    if (!count) data = (const uint8_t *)"";
    if (!length) key = (const uint8_t *)"";
    return keyed ? !mbedtls_md_hmac(md, key, length, data, count, out) : !mbedtls_md(md, data, count, out);
}

static mbedtls_ecp_keypair *p256_key(mbedtls_pk_context *pk, const uint8_t *pem, size_t len, bool signing) {
    if (!len || len >= INT_MAX || memchr(pem, 0, len)) return NULL;
    uint8_t *text = hl_alloc(len + 1);
    if (!text) return NULL;
    memcpy(text, pem, len);
    text[len] = 0;
    int status = signing ? mbedtls_pk_parse_key(pk, text, len + 1, NULL, 0, crypto_random, NULL)
                         : mbedtls_pk_parse_public_key(pk, text, len + 1);
    crypto_wipe(text, len + 1);
    hl_free(text);
    if (status || !mbedtls_pk_can_do(pk, MBEDTLS_PK_ECDSA)) return NULL;
    mbedtls_ecp_keypair *key = mbedtls_pk_ec(*pk);
    return key && key->grp.id == MBEDTLS_ECP_DP_SECP256R1 ? key : NULL;
}

bool hl_p256_sign(const uint8_t *pem, size_t len, const uint8_t *data, size_t count,
                  uint8_t *out, size_t size) {
    if (size != 64) return false;
    mbedtls_pk_context pk;
    mbedtls_pk_init(&pk);
    mbedtls_ecp_keypair *key = p256_key(&pk, pem, len, true);
    mbedtls_mpi r, s;
    mbedtls_mpi_init(&r);
    mbedtls_mpi_init(&s);
    uint8_t hash[32];
    bool ok = key && !mbedtls_sha256(data, count, hash, 0) &&
        !mbedtls_ecdsa_sign(&key->grp, &r, &s, &key->d, hash, sizeof hash, crypto_random, NULL) &&
        !mbedtls_mpi_write_binary(&r, out, 32) && !mbedtls_mpi_write_binary(&s, out + 32, 32);
    mbedtls_mpi_free(&r);
    mbedtls_mpi_free(&s);
    mbedtls_pk_free(&pk);
    return ok;
}

int32_t hl_p256_verify(const uint8_t *pem, size_t len, const uint8_t *data, size_t count,
                       const uint8_t *bytes, size_t size) {
    if (size != 64) return 0;
    mbedtls_pk_context pk;
    mbedtls_pk_init(&pk);
    mbedtls_ecp_keypair *key = p256_key(&pk, pem, len, false);
    mbedtls_mpi r, s;
    mbedtls_mpi_init(&r);
    mbedtls_mpi_init(&s);
    uint8_t hash[32];
    int result = -1;
    if (key && !mbedtls_sha256(data, count, hash, 0) &&
        !mbedtls_mpi_read_binary(&r, bytes, 32) && !mbedtls_mpi_read_binary(&s, bytes + 32, 32)) {
        int status = mbedtls_ecdsa_verify(&key->grp, hash, sizeof hash, &key->Q, &r, &s);
        result = !status ? 1 : status == MBEDTLS_ERR_ECP_VERIFY_FAILED ? 0 : -1;
    }
    mbedtls_mpi_free(&r);
    mbedtls_mpi_free(&s);
    mbedtls_pk_free(&pk);
    return result;
}

bool hl_legacy_des(const uint8_t *key, size_t keys, const uint8_t *iv, size_t ivs,
                   const uint8_t *data, size_t count, bool encrypt, uint8_t *out, size_t capacity) {
    if (keys != 24 || ivs != 8 || !count || count % 8 || capacity < count) return false;
    mbedtls_des3_context ctx;
    mbedtls_des3_init(&ctx);
    uint8_t vector[8];
    memcpy(vector, iv, sizeof vector);
    int status = encrypt ? mbedtls_des3_set3key_enc(&ctx, key) : mbedtls_des3_set3key_dec(&ctx, key);
    bool ok = !status && !mbedtls_des3_crypt_cbc(&ctx, encrypt ? MBEDTLS_DES_ENCRYPT : MBEDTLS_DES_DECRYPT,
                                                 count, vector, data, out);
    mbedtls_des3_free(&ctx);
    return ok;
}
