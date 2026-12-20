#ifndef HILEN_NUMBER_H
#define HILEN_NUMBER_H

#include "abi.h"
#include <stdckdint.h>
#include <stdint.h>

#include "system.h"

typedef unsigned __int128 hilen_uint128;

HILEN_CALL double hilen_rest(double value, double by);
HILEN_CALL int64_t hilen_power(int64_t base, int64_t power, int64_t is_signed, int64_t bits,
                   const char *message);
HILEN_CALL void hilen_int128_operator(int64_t op, int64_t is_signed, const uint64_t *left,
                        const uint64_t *right, uint64_t *out, const char *message);
HILEN_CALL void hilen_int128_shift(int64_t up, int64_t is_signed, const uint64_t *value, const uint64_t *amount,
                     uint64_t *out);
HILEN_CALL double hilen_int128_to_double(uint64_t low, uint64_t high, int64_t is_signed);
HILEN_CALL void hilen_double_to_int128(double value, int64_t is_signed, uint64_t *out, const char *message);
HILEN_CALL int64_t hilen_double_index(double index);

HILEN_CALL uint64_t double_hash(double value);
HILEN_CALL uint64_t float_hash(float value);
HILEN_CALL uint64_t int64_hash(int64_t value);
HILEN_CALL uint64_t uint64_hash(uint64_t value);
HILEN_CALL uint64_t int8_hash(int32_t value);
HILEN_CALL uint64_t int16_hash(int32_t value);
HILEN_CALL uint64_t int32_hash(int32_t value);
HILEN_CALL uint64_t int128_hash(__int128 value);
HILEN_CALL uint64_t uint8_hash(int32_t value);
HILEN_CALL uint64_t uint16_hash(int32_t value);
HILEN_CALL uint64_t uint32_hash(uint32_t value);
HILEN_CALL uint64_t uint128_hash(unsigned __int128 value);

#define HILEN_CHECKED(Class, type, bits, last, named, range, least, most, lowest, past)            \
    static inline type Class##_add(type a, type b) {                                              \
        type sum = 0;                                                                             \
        if (ckd_add(&sum, a, b)) {                                                                \
            hilen_fail("the result of `+` does not fit " named ", which holds " range);           \
        }                                                                                         \
        return sum;                                                                               \
    }                                                                                             \
    static inline type Class##_sub(type a, type b) {                                              \
        type difference = 0;                                                                      \
        if (ckd_sub(&difference, a, b)) {                                                         \
            hilen_fail("the result of `-` does not fit " named ", which holds " range);           \
        }                                                                                         \
        return difference;                                                                        \
    }                                                                                             \
    static inline type Class##_mul(type a, type b) {                                              \
        type product = 0;                                                                         \
        if (ckd_mul(&product, a, b)) {                                                            \
            hilen_fail("the result of `*` does not fit " named ", which holds " range);           \
        }                                                                                         \
        return product;                                                                           \
    }                                                                                             \
    static inline type Class##_shl(type value, hilen_uint128 by) {                                    \
        if (by >= bits) {                                                                         \
            hilen_fail("a shift moves " named " by 0 to " last " bits");                          \
        }                                                                                         \
        return (type)((uint64_t)value << by);                                                     \
    }                                                                                             \
    static inline type Class##_from_double(double value) {                                             \
        double cut = __builtin_trunc(value);                                                      \
        if (!(cut >= lowest && cut < past)) {                                                     \
            hilen_fail("a number does not fit " named ", which holds " range);                    \
        }                                                                                         \
        return (type)cut;                                                                         \
    }                                                                                             \
    static inline type Class##_from_int128(__int128 value) {                                      \
        if (value < least || value > most) {                                                      \
            hilen_fail("a number does not fit " named ", which holds " range);                    \
        }                                                                                         \
        return (type)value;                                                                       \
    }                                                                                             \
    static inline type Class##_from_uint128(hilen_uint128 value) {                                   \
        if (value > most) {                                                                       \
            hilen_fail("a number does not fit " named ", which holds " range);                    \
        }                                                                                         \
        return (type)value;                                                                       \
    }

#define HILEN_SIGNED(Class, type, bits, last, named, range, least, most, lowest, past)             \
    HILEN_CHECKED(Class, type, bits, last, named, range, least, most, lowest, past)                \
    static inline type Class##_div(type a, type b) {                                              \
        if (b == 0) {                                                                             \
            hilen_fail("division by 0");                                                           \
        }                                                                                         \
        if (a == least && b == -1) {                                                              \
            hilen_fail("the result of `/` does not fit " named ", which holds " range);           \
        }                                                                                         \
        return (type)(a / b);                                                                     \
    }                                                                                             \
    static inline type Class##_rem(type a, type b) {                                              \
        if (b == 0) {                                                                             \
            hilen_fail("division by 0");                                                           \
        }                                                                                         \
        return (type)(a % (b == -1 ? 1 : b));                                                     \
    }                                                                                             \
    static inline type Class##_shr(type value, hilen_uint128 by) {                                    \
        if (by >= bits) {                                                                         \
            hilen_fail("a shift moves " named " by 0 to " last " bits");                          \
        }                                                                                         \
        return (type)((int64_t)value >> by);                                                      \
    }

#define HILEN_UNSIGNED(Class, type, bits, last, named, range, most, past)                          \
    HILEN_CHECKED(Class, type, bits, last, named, range, 0, most, 0.0, past)                       \
    static inline type Class##_div(type a, type b) {                                              \
        if (b == 0) {                                                                             \
            hilen_fail("division by 0");                                                           \
        }                                                                                         \
        return (type)(a / b);                                                                     \
    }                                                                                             \
    static inline type Class##_rem(type a, type b) {                                              \
        if (b == 0) {                                                                             \
            hilen_fail("division by 0");                                                           \
        }                                                                                         \
        return (type)(a % b);                                                                     \
    }                                                                                             \
    static inline type Class##_shr(type value, hilen_uint128 by) {                                    \
        if (by >= bits) {                                                                         \
            hilen_fail("a shift moves " named " by 0 to " last " bits");                          \
        }                                                                                         \
        return (type)((uint64_t)value >> by);                                                     \
    }

HILEN_SIGNED(int8, int8_t, 8, "7", "an `I8`", "-128 to 127", INT8_MIN, INT8_MAX, -0x1p7, 0x1p7)
HILEN_SIGNED(int16, int16_t, 16, "15", "an `I16`", "-32768 to 32767", INT16_MIN, INT16_MAX, -0x1p15, 0x1p15)
HILEN_SIGNED(int32, int32_t, 32, "31", "an `I32`", "-2147483648 to 2147483647", INT32_MIN, INT32_MAX, -0x1p31, 0x1p31)
HILEN_SIGNED(int64, int64_t, 64, "63", "an `I64`", "-9223372036854775808 to 9223372036854775807", INT64_MIN, INT64_MAX, -0x1p63, 0x1p63)
HILEN_UNSIGNED(uint8, uint8_t, 8, "7", "a `U8`", "0 to 255", UINT8_MAX, 0x1p8)
HILEN_UNSIGNED(uint16, uint16_t, 16, "15", "a `U16`", "0 to 65535", UINT16_MAX, 0x1p16)
HILEN_UNSIGNED(uint32, uint32_t, 32, "31", "a `U32`", "0 to 4294967295", UINT32_MAX, 0x1p32)
HILEN_UNSIGNED(uint64, uint64_t, 64, "63", "a `U64`", "0 to 18446744073709551615", UINT64_MAX, 0x1p64)

static inline __int128 int128_from_uint128(hilen_uint128 value) {
    if ((__int128)value < 0) {
        hilen_fail("a number does not fit an `I128`, which holds -170141183460469231731687303715884105728 to 170141183460469231731687303715884105727");
    }
    return (__int128)value;
}

static inline hilen_uint128 uint128_from_int128(__int128 value) {
    if (value < 0) {
        hilen_fail("a number does not fit a `U128`, which holds 0 to 340282366920938463463374607431768211455");
    }
    return (hilen_uint128)value;
}

#endif
