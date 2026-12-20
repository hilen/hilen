#include <math.h>
#include <stdckdint.h>
#include <stdio.h>

#include "dictionary.h"
#include "memory.h"
#include "number.h"

HILEN_CALL double hilen_rest(double value, double by) {
    return fmod(value, by);
}

static hilen_uint128 hilen_most(int64_t is_signed, int64_t bits) {
    if (is_signed) {
        return ((hilen_uint128)1 << (bits - 1)) - 1;
    }
    return bits == 128 ? ~(hilen_uint128)0 : (((hilen_uint128)1 << bits) - 1);
}

static hilen_uint128 hilen_power_wide(hilen_uint128 base, hilen_uint128 power, int64_t is_signed,
                                       int64_t bits, const char *message) {
    int negative = is_signed && (__int128)base < 0;
    hilen_uint128 size = negative ? -base : base;
    int odd = (int)(power & 1);
    hilen_uint128 limit = hilen_most(is_signed, bits) + (negative && odd ? 1 : 0);
    hilen_uint128 result = 1;
    int high = size > limit;
    while (power != 0) {
        if (power & 1) {
            if (high || (size != 0 && result > limit / size)) {
                hilen_stop(message);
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

HILEN_CALL int64_t hilen_power(int64_t base, int64_t power, int64_t is_signed, int64_t bits,
                      const char *message) {
    if (is_signed && power < 0) {
        hilen_stop("a whole number has no power below 0");
    }
    hilen_uint128 wide_base = is_signed ? (hilen_uint128)(__int128)base : (hilen_uint128)(uint64_t)base;
    return (int64_t)hilen_power_wide(wide_base, (hilen_uint128)(uint64_t)power, is_signed, bits,
                                       message);
}

static int hilen_times(hilen_uint128 first, hilen_uint128 second, hilen_uint128 *out) {
    *out = first * second;
    return first != 0 && second > ~(hilen_uint128)0 / first;
}

enum { WIDE_ADD = 0, WIDE_SUBTRACT = 1, WIDE_MULTIPLY = 2, WIDE_DIVIDE = 3, WIDE_REST = 4, WIDE_POWER = 5 };

HILEN_CALL void hilen_int128_operator(int64_t op, int64_t is_signed, const uint64_t *left, const uint64_t *right,
                       uint64_t *out, const char *message) {
    hilen_uint128 first = ((hilen_uint128)left[1] << 64) | left[0];
    hilen_uint128 second = ((hilen_uint128)right[1] << 64) | right[0];
    hilen_uint128 result = 0;
    bool over = false;
    if ((op == WIDE_DIVIDE || op == WIDE_REST) && second == 0) {
        hilen_stop("division by 0");
    }
    if (is_signed) {
        __int128 a = (__int128)first;
        __int128 b = (__int128)second;
        __int128 made = 0;
        __int128 least = (__int128)((hilen_uint128)1 << 127);
        switch (op) {
        case WIDE_ADD:
            over = ckd_add(&made, a, b);
            break;
        case WIDE_SUBTRACT:
            over = ckd_sub(&made, a, b);
            break;
        case WIDE_MULTIPLY: {
            int negative = (a < 0) != (b < 0);
            hilen_uint128 size = 0;
            over = hilen_times(a < 0 ? -first : first, b < 0 ? -second : second, &size);
            over = over || size > ((hilen_uint128)1 << 127) - (negative ? 0 : 1);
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
                hilen_stop("a whole number has no power below 0");
            }
            made = (__int128)hilen_power_wide(first, second, 1, 128, message);
            break;
        }
        result = (hilen_uint128)made;
    } else {
        switch (op) {
        case WIDE_ADD:
            over = ckd_add(&result, first, second);
            break;
        case WIDE_SUBTRACT:
            over = ckd_sub(&result, first, second);
            break;
        case WIDE_MULTIPLY:
            over = hilen_times(first, second, &result);
            break;
        case WIDE_DIVIDE:
            result = first / second;
            break;
        case WIDE_REST:
            result = first % second;
            break;
        default:
            result = hilen_power_wide(first, second, 0, 128, message);
            break;
        }
    }
    if (over) {
        hilen_stop(message);
    }
    out[0] = (uint64_t)result;
    out[1] = (uint64_t)(result >> 64);
}

HILEN_CALL void hilen_int128_shift(int64_t up, int64_t is_signed, const uint64_t *value, const uint64_t *amount,
                        uint64_t *out) {
    hilen_uint128 by = ((hilen_uint128)amount[1] << 64) | amount[0];
    if (by >= 128) {
        hilen_stop(is_signed ? "a shift moves an `I128` by 0 to 127 bits"
                            : "a shift moves a `U128` by 0 to 127 bits");
    }
    hilen_uint128 moved = ((hilen_uint128)value[1] << 64) | value[0];
    if (up) {
        moved <<= by;
    } else if (is_signed) {
        moved = (hilen_uint128)((__int128)moved >> by);
    } else {
        moved >>= by;
    }
    out[0] = (uint64_t)moved;
    out[1] = (uint64_t)(moved >> 64);
}

HILEN_CALL double hilen_int128_to_double(uint64_t low, uint64_t high, int64_t is_signed) {
    hilen_uint128 value = ((hilen_uint128)high << 64) | low;
    return is_signed ? (double)(__int128)value : (double)value;
}

HILEN_CALL void hilen_double_to_int128(double value, int64_t is_signed, uint64_t *out, const char *message) {
    double whole = trunc(value);
    double top = is_signed ? 0x1p127 : 0x1p128;
    double bottom = is_signed ? -0x1p127 : 0.0;
    if (!(whole >= bottom && whole < top)) {
        hilen_stop(message);
    }
    hilen_uint128 result = is_signed ? (hilen_uint128)(__int128)whole : (hilen_uint128)whole;
    out[0] = (uint64_t)result;
    out[1] = (uint64_t)(result >> 64);
}

HILEN_CALL int64_t hilen_double_index(double index) {
    if (index != floor(index) || !(index >= -9e18 && index <= 9e18)) {
        char message[96] = {};
        snprintf(message, sizeof message, "the index %g is no whole number", index);
        hilen_stop(message);
    }
    return (int64_t)index;
}

static uint64_t hilen_hash_int128(unsigned __int128 value) {
    uint64_t low = hilen_hash_bits(HILEN_HASH_START, (uint64_t)value);
    return hilen_hash_bits(low, (uint64_t)(value >> 64));
}

HILEN_CALL uint64_t double_hash(double value) {
    return hilen_hash_double(HILEN_HASH_START, value);
}

HILEN_CALL uint64_t float_hash(float value) {
    return hilen_hash_double(HILEN_HASH_START, (double)value);
}

HILEN_CALL uint64_t int64_hash(int64_t value) {
    return hilen_hash_bits(HILEN_HASH_START, (uint64_t)value);
}

HILEN_CALL uint64_t uint64_hash(uint64_t value) {
    return hilen_hash_bits(HILEN_HASH_START, value);
}

HILEN_CALL uint64_t int8_hash(int32_t value) {
    return hilen_hash_bits(HILEN_HASH_START, (uint64_t)(uint8_t)value);
}

HILEN_CALL uint64_t int16_hash(int32_t value) {
    return hilen_hash_bits(HILEN_HASH_START, (uint64_t)(uint16_t)value);
}

HILEN_CALL uint64_t int32_hash(int32_t value) {
    return hilen_hash_bits(HILEN_HASH_START, (uint64_t)(uint32_t)value);
}

HILEN_CALL uint64_t int128_hash(__int128 value) {
    return hilen_hash_int128((unsigned __int128)value);
}

HILEN_CALL uint64_t uint8_hash(int32_t value) {
    return hilen_hash_bits(HILEN_HASH_START, (uint8_t)value);
}

HILEN_CALL uint64_t uint16_hash(int32_t value) {
    return hilen_hash_bits(HILEN_HASH_START, (uint16_t)value);
}

HILEN_CALL uint64_t uint32_hash(uint32_t value) {
    return hilen_hash_bits(HILEN_HASH_START, value);
}

HILEN_CALL uint64_t uint128_hash(unsigned __int128 value) {
    return hilen_hash_int128(value);
}
