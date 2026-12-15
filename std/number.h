#ifndef MATH_NUMBER_H
#define MATH_NUMBER_H

#include <math.h>
#include <stdckdint.h>
#include <stdint.h>

#include "system.h"

typedef unsigned __int128 math_uint128;

double math_rest(double value, double by);
int64_t math_power(int64_t base, int64_t power, int64_t is_signed, int64_t bits,
                   const char *message);
void math_int128_operator(int64_t op, int64_t is_signed, const uint64_t *left,
                        const uint64_t *right, uint64_t *out, const char *message);
void math_int128_shift(int64_t up, int64_t is_signed, const uint64_t *value, math_uint128 by,
                     uint64_t *out);
double math_int128_to_double(uint64_t low, uint64_t high, int64_t is_signed);
void math_double_to_int128(double value, int64_t is_signed, uint64_t *out, const char *message);
int64_t math_double_index(double index);

uint64_t double_hash(double value);
uint64_t float_hash(float value);
uint64_t int64_hash(int64_t value);
uint64_t uint64_hash(uint64_t value);
uint64_t int8_hash(int8_t value);
uint64_t int16_hash(int16_t value);
uint64_t int32_hash(int32_t value);
uint64_t int128_hash(__int128 value);
uint64_t uint8_hash(uint8_t value);
uint64_t uint16_hash(uint16_t value);
uint64_t uint32_hash(uint32_t value);
uint64_t uint128_hash(unsigned __int128 value);

#define MATH_CHECKED(Class, type, bits, last, named, range, least, most, lowest, past)            \
    static inline type Class##_add(type a, type b) {                                              \
        type sum = 0;                                                                             \
        if (ckd_add(&sum, a, b)) {                                                                \
            math_fail("the result of `+` does not fit " named ", which holds " range);           \
        }                                                                                         \
        return sum;                                                                               \
    }                                                                                             \
    static inline type Class##_sub(type a, type b) {                                              \
        type difference = 0;                                                                      \
        if (ckd_sub(&difference, a, b)) {                                                         \
            math_fail("the result of `-` does not fit " named ", which holds " range);           \
        }                                                                                         \
        return difference;                                                                        \
    }                                                                                             \
    static inline type Class##_mul(type a, type b) {                                              \
        type product = 0;                                                                         \
        if (ckd_mul(&product, a, b)) {                                                            \
            math_fail("the result of `*` does not fit " named ", which holds " range);           \
        }                                                                                         \
        return product;                                                                           \
    }                                                                                             \
    static inline type Class##_shl(type value, math_uint128 by) {                                    \
        if (by >= bits) {                                                                         \
            math_fail("a shift moves " named " by 0 to " last " bits");                          \
        }                                                                                         \
        return (type)((uint64_t)value << by);                                                     \
    }                                                                                             \
    static inline type Class##_from_double(double value) {                                             \
        double cut = trunc(value);                                                                \
        if (!(cut >= lowest && cut < past)) {                                                     \
            math_fail("a number does not fit " named ", which holds " range);                    \
        }                                                                                         \
        return (type)cut;                                                                         \
    }                                                                                             \
    static inline type Class##_from_int128(__int128 value) {                                      \
        if (value < least || value > most) {                                                      \
            math_fail("a number does not fit " named ", which holds " range);                    \
        }                                                                                         \
        return (type)value;                                                                       \
    }                                                                                             \
    static inline type Class##_from_uint128(math_uint128 value) {                                   \
        if (value > most) {                                                                       \
            math_fail("a number does not fit " named ", which holds " range);                    \
        }                                                                                         \
        return (type)value;                                                                       \
    }

#define MATH_SIGNED(Class, type, bits, last, named, range, least, most, lowest, past)             \
    MATH_CHECKED(Class, type, bits, last, named, range, least, most, lowest, past)                \
    static inline type Class##_div(type a, type b) {                                              \
        if (b == 0) {                                                                             \
            math_fail("division by 0");                                                           \
        }                                                                                         \
        if (a == least && b == -1) {                                                              \
            math_fail("the result of `/` does not fit " named ", which holds " range);           \
        }                                                                                         \
        return (type)(a / b);                                                                     \
    }                                                                                             \
    static inline type Class##_rem(type a, type b) {                                              \
        if (b == 0) {                                                                             \
            math_fail("division by 0");                                                           \
        }                                                                                         \
        return (type)(a % (b == -1 ? 1 : b));                                                     \
    }                                                                                             \
    static inline type Class##_shr(type value, math_uint128 by) {                                    \
        if (by >= bits) {                                                                         \
            math_fail("a shift moves " named " by 0 to " last " bits");                          \
        }                                                                                         \
        return (type)((int64_t)value >> by);                                                      \
    }

#define MATH_UNSIGNED(Class, type, bits, last, named, range, most, past)                          \
    MATH_CHECKED(Class, type, bits, last, named, range, 0, most, 0.0, past)                       \
    static inline type Class##_div(type a, type b) {                                              \
        if (b == 0) {                                                                             \
            math_fail("division by 0");                                                           \
        }                                                                                         \
        return (type)(a / b);                                                                     \
    }                                                                                             \
    static inline type Class##_rem(type a, type b) {                                              \
        if (b == 0) {                                                                             \
            math_fail("division by 0");                                                           \
        }                                                                                         \
        return (type)(a % b);                                                                     \
    }                                                                                             \
    static inline type Class##_shr(type value, math_uint128 by) {                                    \
        if (by >= bits) {                                                                         \
            math_fail("a shift moves " named " by 0 to " last " bits");                          \
        }                                                                                         \
        return (type)((uint64_t)value >> by);                                                     \
    }

MATH_SIGNED(int8, int8_t, 8, "7", "an `I8`", "-128 to 127", INT8_MIN, INT8_MAX, -0x1p7, 0x1p7)
MATH_SIGNED(int16, int16_t, 16, "15", "an `I16`", "-32768 to 32767", INT16_MIN, INT16_MAX, -0x1p15, 0x1p15)
MATH_SIGNED(int32, int32_t, 32, "31", "an `I32`", "-2147483648 to 2147483647", INT32_MIN, INT32_MAX, -0x1p31, 0x1p31)
MATH_SIGNED(int64, int64_t, 64, "63", "a `Z`", "-9223372036854775808 to 9223372036854775807", INT64_MIN, INT64_MAX, -0x1p63, 0x1p63)
MATH_UNSIGNED(uint8, uint8_t, 8, "7", "a `U8`", "0 to 255", UINT8_MAX, 0x1p8)
MATH_UNSIGNED(uint16, uint16_t, 16, "15", "a `U16`", "0 to 65535", UINT16_MAX, 0x1p16)
MATH_UNSIGNED(uint32, uint32_t, 32, "31", "a `U32`", "0 to 4294967295", UINT32_MAX, 0x1p32)
MATH_UNSIGNED(uint64, uint64_t, 64, "63", "an `N`", "0 to 18446744073709551615", UINT64_MAX, 0x1p64)

static inline __int128 int128_from_uint128(math_uint128 value) {
    if ((__int128)value < 0) {
        math_fail("a number does not fit an `I128`, which holds -170141183460469231731687303715884105728 to 170141183460469231731687303715884105727");
    }
    return (__int128)value;
}

static inline math_uint128 uint128_from_int128(__int128 value) {
    if (value < 0) {
        math_fail("a number does not fit a `U128`, which holds 0 to 340282366920938463463374607431768211455");
    }
    return (math_uint128)value;
}

#endif
