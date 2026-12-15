#include <math.h>
#include <stdckdint.h>
#include <stdio.h>

#include "dictionary.h"
#include "memory.h"
#include "number.h"

double math_rest(double value, double by) {
    return fmod(value, by);
}

static math_uint128 math_most(int64_t is_signed, int64_t bits) {
    if (is_signed) {
        return ((math_uint128)1 << (bits - 1)) - 1;
    }
    return bits == 128 ? ~(math_uint128)0 : (((math_uint128)1 << bits) - 1);
}

static math_uint128 math_power_wide(math_uint128 base, math_uint128 power, int64_t is_signed,
                                       int64_t bits, const char *message) {
    int negative = is_signed && (__int128)base < 0;
    math_uint128 size = negative ? -base : base;
    int odd = (int)(power & 1);
    math_uint128 limit = math_most(is_signed, bits) + (negative && odd ? 1 : 0);
    math_uint128 result = 1;
    int high = size > limit;
    while (power != 0) {
        if (power & 1) {
            if (high || (size != 0 && result > limit / size)) {
                math_stop(message);
            }
            result *= size;
        }
        power >>= 1;
        if (power != 0 && !high) {
            if (size != 0 && size > limit / size) {
                high = 1;
            } else {
                size *= size;
            }
        }
    }
    return negative && odd ? -result : result;
}

int64_t math_power(int64_t base, int64_t power, int64_t is_signed, int64_t bits,
                      const char *message) {
    if (is_signed && power < 0) {
        math_stop("a whole number has no power below 0");
    }
    math_uint128 wide_base = is_signed ? (math_uint128)(__int128)base : (math_uint128)(uint64_t)base;
    return (int64_t)math_power_wide(wide_base, (math_uint128)(uint64_t)power, is_signed, bits,
                                       message);
}

static int math_times(math_uint128 first, math_uint128 second, math_uint128 *out) {
    *out = first * second;
    return first != 0 && second > ~(math_uint128)0 / first;
}

enum { WIDE_ADD = 0, WIDE_SUBTRACT = 1, WIDE_MULTIPLY = 2, WIDE_DIVIDE = 3, WIDE_REST = 4, WIDE_POWER = 5 };

void math_int128_operator(int64_t op, int64_t is_signed, const uint64_t *left, const uint64_t *right,
                       uint64_t *out, const char *message) {
    math_uint128 first = ((math_uint128)left[1] << 64) | left[0];
    math_uint128 second = ((math_uint128)right[1] << 64) | right[0];
    math_uint128 result = 0;
    bool over = false;
    if ((op == WIDE_DIVIDE || op == WIDE_REST) && second == 0) {
        math_stop("division by 0");
    }
    if (is_signed) {
        __int128 a = (__int128)first;
        __int128 b = (__int128)second;
        __int128 made = 0;
        __int128 least = (__int128)((math_uint128)1 << 127);
        switch (op) {
        case WIDE_ADD:
            over = ckd_add(&made, a, b);
            break;
        case WIDE_SUBTRACT:
            over = ckd_sub(&made, a, b);
            break;
        case WIDE_MULTIPLY: {
            int negative = (a < 0) != (b < 0);
            math_uint128 size = 0;
            over = math_times(a < 0 ? -first : first, b < 0 ? -second : second, &size);
            over = over || size > ((math_uint128)1 << 127) - (negative ? 0 : 1);
            made = (__int128)(negative ? -size : size);
            break;
        }
        case WIDE_DIVIDE:
            over = a == least && b == -1;
            made = over ? 0 : a / b;
            break;
        case WIDE_REST:
            made = b == -1 ? 0 : a % b;
            break;
        default:
            if (b < 0) {
                math_stop("a whole number has no power below 0");
            }
            made = (__int128)math_power_wide(first, second, 1, 128, message);
            break;
        }
        result = (math_uint128)made;
    } else {
        switch (op) {
        case WIDE_ADD:
            over = ckd_add(&result, first, second);
            break;
        case WIDE_SUBTRACT:
            over = ckd_sub(&result, first, second);
            break;
        case WIDE_MULTIPLY:
            over = math_times(first, second, &result);
            break;
        case WIDE_DIVIDE:
            result = first / second;
            break;
        case WIDE_REST:
            result = first % second;
            break;
        default:
            result = math_power_wide(first, second, 0, 128, message);
            break;
        }
    }
    if (over) {
        math_stop(message);
    }
    out[0] = (uint64_t)result;
    out[1] = (uint64_t)(result >> 64);
}

void math_int128_shift(int64_t up, int64_t is_signed, const uint64_t *value, math_uint128 by,
                        uint64_t *out) {
    if (by >= 128) {
        math_stop(is_signed ? "a shift moves an `I128` by 0 to 127 bits"
                            : "a shift moves a `U128` by 0 to 127 bits");
    }
    math_uint128 moved = ((math_uint128)value[1] << 64) | value[0];
    if (up) {
        moved <<= by;
    } else if (is_signed) {
        moved = (math_uint128)((__int128)moved >> by);
    } else {
        moved >>= by;
    }
    out[0] = (uint64_t)moved;
    out[1] = (uint64_t)(moved >> 64);
}

double math_int128_to_double(uint64_t low, uint64_t high, int64_t is_signed) {
    math_uint128 value = ((math_uint128)high << 64) | low;
    return is_signed ? (double)(__int128)value : (double)value;
}

void math_double_to_int128(double value, int64_t is_signed, uint64_t *out, const char *message) {
    double whole = trunc(value);
    double top = is_signed ? 0x1p127 : 0x1p128;
    double bottom = is_signed ? -0x1p127 : 0.0;
    if (!(whole >= bottom && whole < top)) {
        math_stop(message);
    }
    math_uint128 result = is_signed ? (math_uint128)(__int128)whole : (math_uint128)whole;
    out[0] = (uint64_t)result;
    out[1] = (uint64_t)(result >> 64);
}

int64_t math_double_index(double index) {
    if (index != floor(index) || !(index >= -9e18 && index <= 9e18)) {
        char message[96] = {};
        snprintf(message, sizeof message, "the index %g is no whole number", index);
        math_stop(message);
    }
    return (int64_t)index;
}

static uint64_t math_hash_int128(unsigned __int128 value) {
    uint64_t low = math_hash_bits(MATH_HASH_START, (uint64_t)value);
    return math_hash_bits(low, (uint64_t)(value >> 64));
}

uint64_t double_hash(double value) {
    return math_hash_double(MATH_HASH_START, value);
}

uint64_t float_hash(float value) {
    return math_hash_double(MATH_HASH_START, (double)value);
}

uint64_t int64_hash(int64_t value) {
    return math_hash_bits(MATH_HASH_START, (uint64_t)value);
}

uint64_t uint64_hash(uint64_t value) {
    return math_hash_bits(MATH_HASH_START, value);
}

uint64_t int8_hash(int8_t value) {
    return math_hash_bits(MATH_HASH_START, (uint64_t)(uint8_t)value);
}

uint64_t int16_hash(int16_t value) {
    return math_hash_bits(MATH_HASH_START, (uint64_t)(uint16_t)value);
}

uint64_t int32_hash(int32_t value) {
    return math_hash_bits(MATH_HASH_START, (uint64_t)(uint32_t)value);
}

uint64_t int128_hash(__int128 value) {
    return math_hash_int128((unsigned __int128)value);
}

uint64_t uint8_hash(uint8_t value) {
    return math_hash_bits(MATH_HASH_START, value);
}

uint64_t uint16_hash(uint16_t value) {
    return math_hash_bits(MATH_HASH_START, value);
}

uint64_t uint32_hash(uint32_t value) {
    return math_hash_bits(MATH_HASH_START, value);
}

uint64_t uint128_hash(unsigned __int128 value) {
    return math_hash_int128(value);
}
