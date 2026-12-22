#ifndef HILEN_NUMBER_H
#define HILEN_NUMBER_H

#include "abi.h"
#include <stdbool.h>
#include <stdckdint.h>
#include <stdint.h>

#include "core.h"
#include "failure.h"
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

#define HILEN_CHECKED(Class, type, bits, last, named, range, least, most, lowest, past) \
    static inline type Class##_add_at(type a, type b, const char *file, int line) { \
        type sum = 0; \
        if (ckd_add(&sum, a, b)) { \
            h_stop(file, line, "%s", "the result of `+` does not fit " named ", which holds " range, 0, 0, 0); \
        } \
        return sum; \
    } \
    static inline type Class##_sub_at(type a, type b, const char *file, int line) { \
        type difference = 0; \
        if (ckd_sub(&difference, a, b)) { \
            h_stop(file, line, "%s", "the result of `-` does not fit " named ", which holds " range, 0, 0, 0); \
        } \
        return difference; \
    } \
    static inline type Class##_mul_at(type a, type b, const char *file, int line) { \
        type product = 0; \
        if (ckd_mul(&product, a, b)) { \
            h_stop(file, line, "%s", "the result of `*` does not fit " named ", which holds " range, 0, 0, 0); \
        } \
        return product; \
    } \
    static inline type Class##_shl_at(type value, hilen_uint128 by, const char *file, int line) { \
        if (by >= bits) { \
            h_stop(file, line, "%s", "a shift moves " named " by 0 to " last " bits", 0, 0, 0); \
        } \
        return (type)((uint64_t)value << by); \
    } \
    static inline type Class##_from_double_at(double value, const char *file, int line) { \
        double cut = __builtin_trunc(value); \
        if (!(cut >= lowest && cut < past)) { \
            h_stop(file, line, "%s", "a number does not fit " named ", which holds " range, 0, 0, 0); \
        } \
        return (type)cut; \
    } \
    static inline type Class##_from_int128_at(__int128 value, const char *file, int line) { \
        if (value < least || value > most) { \
            h_stop(file, line, "%s", "a number does not fit " named ", which holds " range, 0, 0, 0); \
        } \
        return (type)value; \
    } \
    static inline type Class##_from_uint128_at(hilen_uint128 value, const char *file, int line) { \
        if (value > most) { \
            h_stop(file, line, "%s", "a number does not fit " named ", which holds " range, 0, 0, 0); \
        } \
        return (type)value; \
    }

#define HILEN_SIGNED(Class, type, bits, last, named, range, least, most, lowest, past) \
    HILEN_CHECKED(Class, type, bits, last, named, range, least, most, lowest, past) \
    static inline type Class##_div_at(type a, type b, const char *file, int line) { \
        if (b == 0) { \
            h_stop(file, line, "%s", "division by 0", 0, 0, 0); \
        } \
        if (a == least && b == -1) { \
            h_stop(file, line, "%s", "the result of `/` does not fit " named ", which holds " range, 0, 0, 0); \
        } \
        return (type)(a / b); \
    } \
    static inline type Class##_rem_at(type a, type b, const char *file, int line) { \
        if (b == 0) { \
            h_stop(file, line, "%s", "division by 0", 0, 0, 0); \
        } \
        return (type)(a % (b == -1 ? 1 : b)); \
    } \
    static inline type Class##_shr_at(type value, hilen_uint128 by, const char *file, int line) { \
        if (by >= bits) { \
            h_stop(file, line, "%s", "a shift moves " named " by 0 to " last " bits", 0, 0, 0); \
        } \
        return (type)((int64_t)value >> by); \
    }

#define HILEN_UNSIGNED(Class, type, bits, last, named, range, most, past) \
    HILEN_CHECKED(Class, type, bits, last, named, range, 0, most, 0.0, past) \
    static inline type Class##_div_at(type a, type b, const char *file, int line) { \
        if (b == 0) { \
            h_stop(file, line, "%s", "division by 0", 0, 0, 0); \
        } \
        return (type)(a / b); \
    } \
    static inline type Class##_rem_at(type a, type b, const char *file, int line) { \
        if (b == 0) { \
            h_stop(file, line, "%s", "division by 0", 0, 0, 0); \
        } \
        return (type)(a % b); \
    } \
    static inline type Class##_shr_at(type value, hilen_uint128 by, const char *file, int line) { \
        if (by >= bits) { \
            h_stop(file, line, "%s", "a shift moves " named " by 0 to " last " bits", 0, 0, 0); \
        } \
        return (type)((uint64_t)value >> by); \
    }

/* Squares the base while bits of the power are left. */
#define HILEN_POWER(Class, type, named, range) \
    static inline type Class##_pow_at(type base, type power, const char *file, int line) { \
        type result = 1; \
        if (power < 0) { \
            h_stop(file, line, "a whole number has no power below 0", "", 0, 0, 0); \
        } \
        while (power) { \
            bool grown = power & 1 && ckd_mul(&result, result, base); \
            power >>= 1; \
            if (grown || (power && ckd_mul(&base, base, base))) { \
                h_stop(file, line, "%s", "the result of `^` does not fit " named ", which holds " range, 0, 0, 0); \
            } \
        } \
        return result; \
    }

HILEN_SIGNED(int8, int8_t, 8, "7", "an `I8`", "-128 to 127", INT8_MIN, INT8_MAX, -0x1p7, 0x1p7)
HILEN_SIGNED(int16, int16_t, 16, "15", "an `I16`", "-32768 to 32767", INT16_MIN, INT16_MAX, -0x1p15, 0x1p15)
HILEN_SIGNED(int32, int32_t, 32, "31", "an `I32`", "-2147483648 to 2147483647", INT32_MIN, INT32_MAX, -0x1p31, 0x1p31)
HILEN_SIGNED(int64, int64_t, 64, "63", "an `I64`", "-9223372036854775808 to 9223372036854775807", INT64_MIN, INT64_MAX, -0x1p63, 0x1p63)
HILEN_UNSIGNED(uint8, uint8_t, 8, "7", "a `U8`", "0 to 255", UINT8_MAX, 0x1p8)
HILEN_UNSIGNED(uint16, uint16_t, 16, "15", "a `U16`", "0 to 65535", UINT16_MAX, 0x1p16)
HILEN_UNSIGNED(uint32, uint32_t, 32, "31", "a `U32`", "0 to 4294967295", UINT32_MAX, 0x1p32)
HILEN_UNSIGNED(uint64, uint64_t, 64, "63", "a `U64`", "0 to 18446744073709551615", UINT64_MAX, 0x1p64)

#define INT128_MIN ((__int128)INT64_MIN * ((__int128)1 << 64))

static inline __int128 int128_add_at(__int128 a, __int128 b, const char *file, int line) {
    __int128 result = 0;
    if (ckd_add(&result, a, b)) h_stop(file, line, "%s", "the result of `+` does not fit an `I128`, which holds -170141183460469231731687303715884105728 to 170141183460469231731687303715884105727", 0, 0, 0);
    return result;
}

static inline __int128 int128_sub_at(__int128 a, __int128 b, const char *file, int line) {
    __int128 result = 0;
    if (ckd_sub(&result, a, b)) h_stop(file, line, "%s", "the result of `-` does not fit an `I128`, which holds -170141183460469231731687303715884105728 to 170141183460469231731687303715884105727", 0, 0, 0);
    return result;
}

static inline __int128 int128_mul_at(__int128 a, __int128 b, const char *file, int line) {
    __int128 result = 0;
    if (ckd_mul(&result, a, b)) h_stop(file, line, "%s", "the result of `*` does not fit an `I128`, which holds -170141183460469231731687303715884105728 to 170141183460469231731687303715884105727", 0, 0, 0);
    return result;
}

static inline __int128 int128_div_at(__int128 a, __int128 b, const char *file, int line) {
    if (b == 0) h_stop(file, line, "division by 0", "", 0, 0, 0);
    if (a == INT128_MIN && b == -1) h_stop(file, line, "%s", "the result of `/` does not fit an `I128`, which holds -170141183460469231731687303715884105728 to 170141183460469231731687303715884105727", 0, 0, 0);
    hilen_uint128 left = a < 0 ? -(hilen_uint128)a : (hilen_uint128)a;
    hilen_uint128 right = b < 0 ? -(hilen_uint128)b : (hilen_uint128)b;
    hilen_uint128 result = 0;
    hl_wide_divide(&left, &right, &result, 0);
    return (__int128)((a < 0) != (b < 0) ? -result : result);
}

static inline __int128 int128_rem_at(__int128 a, __int128 b, const char *file, int line) {
    if (b == 0) h_stop(file, line, "division by 0", "", 0, 0, 0);
    hilen_uint128 left = a < 0 ? -(hilen_uint128)a : (hilen_uint128)a;
    hilen_uint128 right = b < 0 ? -(hilen_uint128)b : (hilen_uint128)b;
    hilen_uint128 result = 0;
    hl_wide_divide(&left, &right, &result, 1);
    return (__int128)(a < 0 ? -result : result);
}

static inline __int128 int128_shl_at(__int128 value, hilen_uint128 by, const char *file, int line) {
    if (by >= 128) h_stop(file, line, "%s", "a shift moves an `I128` by 0 to 127 bits", 0, 0, 0);
    return (__int128)((hilen_uint128)value << by);
}

static inline __int128 int128_shr_at(__int128 value, hilen_uint128 by, const char *file, int line) {
    if (by >= 128) h_stop(file, line, "%s", "a shift moves an `I128` by 0 to 127 bits", 0, 0, 0);
    return value >> by;
}

static inline __int128 int128_from_double_at(double value, const char *file, int line) {
    double cut = __builtin_trunc(value);
    if (!(cut >= -0x1p127 && cut < 0x1p127)) h_stop(file, line, "%s", "a number does not fit an `I128`, which holds -170141183460469231731687303715884105728 to 170141183460469231731687303715884105727", 0, 0, 0);
    hilen_uint128 magnitude = 0;
    hl_wide_from_real(__builtin_fabs(cut), &magnitude);
    return (__int128)(cut < 0 ? -magnitude : magnitude);
}

static inline hilen_uint128 uint128_add_at(hilen_uint128 a, hilen_uint128 b, const char *file, int line) {
    hilen_uint128 result = 0;
    if (ckd_add(&result, a, b)) h_stop(file, line, "%s", "the result of `+` does not fit a `U128`, which holds 0 to 340282366920938463463374607431768211455", 0, 0, 0);
    return result;
}

static inline hilen_uint128 uint128_sub_at(hilen_uint128 a, hilen_uint128 b, const char *file, int line) {
    hilen_uint128 result = 0;
    if (ckd_sub(&result, a, b)) h_stop(file, line, "%s", "the result of `-` does not fit a `U128`, which holds 0 to 340282366920938463463374607431768211455", 0, 0, 0);
    return result;
}

static inline hilen_uint128 uint128_mul_at(hilen_uint128 a, hilen_uint128 b, const char *file, int line) {
    hilen_uint128 result = 0;
    if (ckd_mul(&result, a, b)) h_stop(file, line, "%s", "the result of `*` does not fit a `U128`, which holds 0 to 340282366920938463463374607431768211455", 0, 0, 0);
    return result;
}

static inline hilen_uint128 uint128_div_at(hilen_uint128 a, hilen_uint128 b, const char *file, int line) {
    if (b == 0) h_stop(file, line, "division by 0", "", 0, 0, 0);
    hilen_uint128 result = 0;
    hl_wide_divide(&a, &b, &result, 0);
    return result;
}

static inline hilen_uint128 uint128_rem_at(hilen_uint128 a, hilen_uint128 b, const char *file, int line) {
    if (b == 0) h_stop(file, line, "division by 0", "", 0, 0, 0);
    hilen_uint128 result = 0;
    hl_wide_divide(&a, &b, &result, 1);
    return result;
}

static inline hilen_uint128 uint128_shl_at(hilen_uint128 value, hilen_uint128 by, const char *file, int line) {
    if (by >= 128) h_stop(file, line, "%s", "a shift moves a `U128` by 0 to 127 bits", 0, 0, 0);
    return (hilen_uint128)((hilen_uint128)value << by);
}

static inline hilen_uint128 uint128_shr_at(hilen_uint128 value, hilen_uint128 by, const char *file, int line) {
    if (by >= 128) h_stop(file, line, "%s", "a shift moves a `U128` by 0 to 127 bits", 0, 0, 0);
    return value >> by;
}

static inline hilen_uint128 uint128_from_double_at(double value, const char *file, int line) {
    double cut = __builtin_trunc(value);
    if (!(cut >= 0.0 && cut < 0x1p128)) h_stop(file, line, "%s", "a number does not fit a `U128`, which holds 0 to 340282366920938463463374607431768211455", 0, 0, 0);
    hilen_uint128 magnitude = 0;
    hl_wide_from_real(__builtin_fabs(cut), &magnitude);
    return (hilen_uint128)(cut < 0 ? -magnitude : magnitude);
}

static inline __int128 int128_from_uint128_at(hilen_uint128 value, const char *file, int line) {
    if ((__int128)value < 0) h_stop(file, line, "%s", "a number does not fit an `I128`, which holds -170141183460469231731687303715884105728 to 170141183460469231731687303715884105727", 0, 0, 0);
    return (__int128)value;
}

static inline hilen_uint128 uint128_from_int128_at(__int128 value, const char *file, int line) {
    if (value < 0) h_stop(file, line, "%s", "a number does not fit a `U128`, which holds 0 to 340282366920938463463374607431768211455", 0, 0, 0);
    return (hilen_uint128)value;
}

HILEN_POWER(int8, int8_t, "an `I8`", "-128 to 127")
HILEN_POWER(int16, int16_t, "an `I16`", "-32768 to 32767")
HILEN_POWER(int32, int32_t, "an `I32`", "-2147483648 to 2147483647")
HILEN_POWER(int64, int64_t, "an `I64`", "-9223372036854775808 to 9223372036854775807")
HILEN_POWER(int128, __int128, "an `I128`", "-170141183460469231731687303715884105728 to 170141183460469231731687303715884105727")
HILEN_POWER(uint8, uint8_t, "a `U8`", "0 to 255")
HILEN_POWER(uint16, uint16_t, "a `U16`", "0 to 65535")
HILEN_POWER(uint32, uint32_t, "a `U32`", "0 to 4294967295")
HILEN_POWER(uint64, uint64_t, "a `U64`", "0 to 18446744073709551615")
HILEN_POWER(uint128, hilen_uint128, "a `U128`", "0 to 340282366920938463463374607431768211455")

/* The place of a failed check is the line of the Hilen source that calls it. */
#define int8_add(a, b) int8_add_at(a, b, __FILE__, __LINE__)
#define int8_sub(a, b) int8_sub_at(a, b, __FILE__, __LINE__)
#define int8_mul(a, b) int8_mul_at(a, b, __FILE__, __LINE__)
#define int8_div(a, b) int8_div_at(a, b, __FILE__, __LINE__)
#define int8_rem(a, b) int8_rem_at(a, b, __FILE__, __LINE__)
#define int8_shl(a, b) int8_shl_at(a, b, __FILE__, __LINE__)
#define int8_shr(a, b) int8_shr_at(a, b, __FILE__, __LINE__)
#define int8_pow(a, b) int8_pow_at(a, b, __FILE__, __LINE__)
#define int8_from_double(value) int8_from_double_at(value, __FILE__, __LINE__)
#define int8_from_int128(value) int8_from_int128_at(value, __FILE__, __LINE__)
#define int8_from_uint128(value) int8_from_uint128_at(value, __FILE__, __LINE__)
#define int16_add(a, b) int16_add_at(a, b, __FILE__, __LINE__)
#define int16_sub(a, b) int16_sub_at(a, b, __FILE__, __LINE__)
#define int16_mul(a, b) int16_mul_at(a, b, __FILE__, __LINE__)
#define int16_div(a, b) int16_div_at(a, b, __FILE__, __LINE__)
#define int16_rem(a, b) int16_rem_at(a, b, __FILE__, __LINE__)
#define int16_shl(a, b) int16_shl_at(a, b, __FILE__, __LINE__)
#define int16_shr(a, b) int16_shr_at(a, b, __FILE__, __LINE__)
#define int16_pow(a, b) int16_pow_at(a, b, __FILE__, __LINE__)
#define int16_from_double(value) int16_from_double_at(value, __FILE__, __LINE__)
#define int16_from_int128(value) int16_from_int128_at(value, __FILE__, __LINE__)
#define int16_from_uint128(value) int16_from_uint128_at(value, __FILE__, __LINE__)
#define int32_add(a, b) int32_add_at(a, b, __FILE__, __LINE__)
#define int32_sub(a, b) int32_sub_at(a, b, __FILE__, __LINE__)
#define int32_mul(a, b) int32_mul_at(a, b, __FILE__, __LINE__)
#define int32_div(a, b) int32_div_at(a, b, __FILE__, __LINE__)
#define int32_rem(a, b) int32_rem_at(a, b, __FILE__, __LINE__)
#define int32_shl(a, b) int32_shl_at(a, b, __FILE__, __LINE__)
#define int32_shr(a, b) int32_shr_at(a, b, __FILE__, __LINE__)
#define int32_pow(a, b) int32_pow_at(a, b, __FILE__, __LINE__)
#define int32_from_double(value) int32_from_double_at(value, __FILE__, __LINE__)
#define int32_from_int128(value) int32_from_int128_at(value, __FILE__, __LINE__)
#define int32_from_uint128(value) int32_from_uint128_at(value, __FILE__, __LINE__)
#define int64_add(a, b) int64_add_at(a, b, __FILE__, __LINE__)
#define int64_sub(a, b) int64_sub_at(a, b, __FILE__, __LINE__)
#define int64_mul(a, b) int64_mul_at(a, b, __FILE__, __LINE__)
#define int64_div(a, b) int64_div_at(a, b, __FILE__, __LINE__)
#define int64_rem(a, b) int64_rem_at(a, b, __FILE__, __LINE__)
#define int64_shl(a, b) int64_shl_at(a, b, __FILE__, __LINE__)
#define int64_shr(a, b) int64_shr_at(a, b, __FILE__, __LINE__)
#define int64_pow(a, b) int64_pow_at(a, b, __FILE__, __LINE__)
#define int64_from_double(value) int64_from_double_at(value, __FILE__, __LINE__)
#define int64_from_int128(value) int64_from_int128_at(value, __FILE__, __LINE__)
#define int64_from_uint128(value) int64_from_uint128_at(value, __FILE__, __LINE__)
#define int128_add(a, b) int128_add_at(a, b, __FILE__, __LINE__)
#define int128_sub(a, b) int128_sub_at(a, b, __FILE__, __LINE__)
#define int128_mul(a, b) int128_mul_at(a, b, __FILE__, __LINE__)
#define int128_div(a, b) int128_div_at(a, b, __FILE__, __LINE__)
#define int128_rem(a, b) int128_rem_at(a, b, __FILE__, __LINE__)
#define int128_shl(a, b) int128_shl_at(a, b, __FILE__, __LINE__)
#define int128_shr(a, b) int128_shr_at(a, b, __FILE__, __LINE__)
#define int128_pow(a, b) int128_pow_at(a, b, __FILE__, __LINE__)
#define int128_from_double(value) int128_from_double_at(value, __FILE__, __LINE__)
#define int128_from_uint128(value) int128_from_uint128_at(value, __FILE__, __LINE__)
#define uint8_add(a, b) uint8_add_at(a, b, __FILE__, __LINE__)
#define uint8_sub(a, b) uint8_sub_at(a, b, __FILE__, __LINE__)
#define uint8_mul(a, b) uint8_mul_at(a, b, __FILE__, __LINE__)
#define uint8_div(a, b) uint8_div_at(a, b, __FILE__, __LINE__)
#define uint8_rem(a, b) uint8_rem_at(a, b, __FILE__, __LINE__)
#define uint8_shl(a, b) uint8_shl_at(a, b, __FILE__, __LINE__)
#define uint8_shr(a, b) uint8_shr_at(a, b, __FILE__, __LINE__)
#define uint8_pow(a, b) uint8_pow_at(a, b, __FILE__, __LINE__)
#define uint8_from_double(value) uint8_from_double_at(value, __FILE__, __LINE__)
#define uint8_from_int128(value) uint8_from_int128_at(value, __FILE__, __LINE__)
#define uint8_from_uint128(value) uint8_from_uint128_at(value, __FILE__, __LINE__)
#define uint16_add(a, b) uint16_add_at(a, b, __FILE__, __LINE__)
#define uint16_sub(a, b) uint16_sub_at(a, b, __FILE__, __LINE__)
#define uint16_mul(a, b) uint16_mul_at(a, b, __FILE__, __LINE__)
#define uint16_div(a, b) uint16_div_at(a, b, __FILE__, __LINE__)
#define uint16_rem(a, b) uint16_rem_at(a, b, __FILE__, __LINE__)
#define uint16_shl(a, b) uint16_shl_at(a, b, __FILE__, __LINE__)
#define uint16_shr(a, b) uint16_shr_at(a, b, __FILE__, __LINE__)
#define uint16_pow(a, b) uint16_pow_at(a, b, __FILE__, __LINE__)
#define uint16_from_double(value) uint16_from_double_at(value, __FILE__, __LINE__)
#define uint16_from_int128(value) uint16_from_int128_at(value, __FILE__, __LINE__)
#define uint16_from_uint128(value) uint16_from_uint128_at(value, __FILE__, __LINE__)
#define uint32_add(a, b) uint32_add_at(a, b, __FILE__, __LINE__)
#define uint32_sub(a, b) uint32_sub_at(a, b, __FILE__, __LINE__)
#define uint32_mul(a, b) uint32_mul_at(a, b, __FILE__, __LINE__)
#define uint32_div(a, b) uint32_div_at(a, b, __FILE__, __LINE__)
#define uint32_rem(a, b) uint32_rem_at(a, b, __FILE__, __LINE__)
#define uint32_shl(a, b) uint32_shl_at(a, b, __FILE__, __LINE__)
#define uint32_shr(a, b) uint32_shr_at(a, b, __FILE__, __LINE__)
#define uint32_pow(a, b) uint32_pow_at(a, b, __FILE__, __LINE__)
#define uint32_from_double(value) uint32_from_double_at(value, __FILE__, __LINE__)
#define uint32_from_int128(value) uint32_from_int128_at(value, __FILE__, __LINE__)
#define uint32_from_uint128(value) uint32_from_uint128_at(value, __FILE__, __LINE__)
#define uint64_add(a, b) uint64_add_at(a, b, __FILE__, __LINE__)
#define uint64_sub(a, b) uint64_sub_at(a, b, __FILE__, __LINE__)
#define uint64_mul(a, b) uint64_mul_at(a, b, __FILE__, __LINE__)
#define uint64_div(a, b) uint64_div_at(a, b, __FILE__, __LINE__)
#define uint64_rem(a, b) uint64_rem_at(a, b, __FILE__, __LINE__)
#define uint64_shl(a, b) uint64_shl_at(a, b, __FILE__, __LINE__)
#define uint64_shr(a, b) uint64_shr_at(a, b, __FILE__, __LINE__)
#define uint64_pow(a, b) uint64_pow_at(a, b, __FILE__, __LINE__)
#define uint64_from_double(value) uint64_from_double_at(value, __FILE__, __LINE__)
#define uint64_from_int128(value) uint64_from_int128_at(value, __FILE__, __LINE__)
#define uint64_from_uint128(value) uint64_from_uint128_at(value, __FILE__, __LINE__)
#define uint128_add(a, b) uint128_add_at(a, b, __FILE__, __LINE__)
#define uint128_sub(a, b) uint128_sub_at(a, b, __FILE__, __LINE__)
#define uint128_mul(a, b) uint128_mul_at(a, b, __FILE__, __LINE__)
#define uint128_div(a, b) uint128_div_at(a, b, __FILE__, __LINE__)
#define uint128_rem(a, b) uint128_rem_at(a, b, __FILE__, __LINE__)
#define uint128_shl(a, b) uint128_shl_at(a, b, __FILE__, __LINE__)
#define uint128_shr(a, b) uint128_shr_at(a, b, __FILE__, __LINE__)
#define uint128_pow(a, b) uint128_pow_at(a, b, __FILE__, __LINE__)
#define uint128_from_double(value) uint128_from_double_at(value, __FILE__, __LINE__)
#define uint128_from_int128(value) uint128_from_int128_at(value, __FILE__, __LINE__)

#endif
