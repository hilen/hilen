#define _GNU_SOURCE
#include "auth.h"
#include <string.h>

#if defined(__APPLE__)
#include <CommonCrypto/CommonCryptoError.h>
#include <CommonCrypto/CommonDigest.h>
#include <CommonCrypto/CommonHMAC.h>
#include <CommonCrypto/CommonKeyDerivation.h>
#elif defined(__linux__) && !defined(__ANDROID__)
#include <linux/if_alg.h>
#include <sys/socket.h>
#include <unistd.h>

static int hash_socket(const uint8_t *key, size_t length) {
    int fd = socket(AF_ALG, SOCK_SEQPACKET | SOCK_CLOEXEC, 0);
    if (fd < 0) return -1;
    struct sockaddr_alg address = {.salg_family = AF_ALG, .salg_type = "hash"};
    strcpy((char *)address.salg_name, length ? "hmac(sha256)" : "sha256");
    int op = -1;
    if (!bind(fd, (struct sockaddr *)&address, sizeof(address)) &&
        (!length || !setsockopt(fd, SOL_ALG, ALG_SET_KEY, key, length))) {
        op = accept4(fd, NULL, NULL, SOCK_CLOEXEC);
    }
    close(fd);
    return op;
}

static bool digest(int fd, const uint8_t *input, size_t length, uint8_t *out) {
    return send(fd, input, length, MSG_NOSIGNAL) == (ssize_t)length && read(fd, out, 32) == 32;
}
#endif

HILEN_CALL bool hl_auth_digest(const uint8_t *key, size_t key_size, const uint8_t *data,
                               size_t size, uint8_t *out, size_t length) {
    if (length != 32 || key_size > UINT32_MAX || size > UINT32_MAX) return false;
#if defined(__APPLE__)
    if (key_size) CCHmac(kCCHmacAlgSHA256, key, key_size, data, size, out);
    else CC_SHA256(data, (CC_LONG)size, out);
    return true;
#elif defined(__linux__) && !defined(__ANDROID__)
    int fd = hash_socket(key, key_size);
    if (fd < 0) return false;
    bool ok = digest(fd, data, size, out);
    close(fd);
    return ok;
#else
    return false;
#endif
}

HILEN_CALL bool hl_auth_derive(const uint8_t *password, size_t length, const uint8_t *salt,
                               size_t size, int64_t iterations, uint8_t *out, size_t capacity) {
    if (!length || length > UINT32_MAX || !size || size > 1024 || capacity != 32 ||
        iterations < 1 || iterations > 1000000) return false;
#if defined(__APPLE__)
    return CCKeyDerivationPBKDF(kCCPBKDF2, (const char *)password, length, salt, size,
                               kCCPRFHmacAlgSHA256, (uint32_t)iterations, out, capacity) == kCCSuccess;
#elif defined(__linux__) && !defined(__ANDROID__)
    int fd = hash_socket(password, length);
    if (fd < 0) return false;
    uint8_t first[1028] = {};
    memcpy(first, salt, size);
    first[size + 3] = 1;
    uint8_t block[32] = {0};
    bool ok = digest(fd, first, size + 4, block);
    if (ok) memcpy(out, block, 32);
    for (int64_t round = 1; ok && round < iterations; round++) {
        ok = digest(fd, block, 32, block);
        if (ok) for (int i = 0; i < 32; i++) out[i] ^= block[i];
    }
    explicit_bzero(block, sizeof(block));
    close(fd);
    return ok;
#else
    return false;
#endif
}
