#ifndef HILEN_AUTH_H
#define HILEN_AUTH_H

#include "abi.h"
#include <stddef.h>
#include <stdint.h>

HILEN_CALL bool hl_auth_digest(const uint8_t *key, size_t key_size, const uint8_t *data,
                               size_t size, uint8_t *out, size_t length);
HILEN_CALL bool hl_auth_derive(const uint8_t *password, size_t length, const uint8_t *salt,
                               size_t size, int64_t iterations, uint8_t *out, size_t capacity);
#endif
