#include <math.h>
#include <stdio.h>

#include "dictionary.h"
#include "memory.h"
#include "number.h"

/* The rest of a division of 2 reals, with the sign of the first one. */
double math_rest(double value, double by) {
    return fmod(value, by);
}

/* The biggest value of a whole number type of `bits` bits. */
static math_wide math_most(int64_t is_signed, int64_t bits) {
    if (is_signed) {
        return ((math_wide)1 << (bits - 1)) - 1;
    }
    return bits == 128 ? ~(math_wide)0 : (((math_wide)1 << bits) - 1);
}

/* A whole number to the power `power`, in a type of `bits` bits. It
   squares the base for each bit of the power, so a big power takes few
   steps. A result that leaves the type stops the program with
   `message`. */
static math_wide math_power_wide(math_wide base, math_wide power, int64_t is_signed,
                                       int64_t bits, const char *message) {
    int negative = is_signed && (__int128)base < 0;
    math_wide size = negative ? -base : base;
    int odd = (int)(power & 1);
    /* The biggest size the result can have. A type with a sign holds 1
       more below 0 than above, and the result is below 0 for a base
       below 0 with an odd power. */
    math_wide limit = math_most(is_signed, bits) + (negative && odd ? 1 : 0);
    math_wide result = 1;
    /* The squared base left the limit, so every use of it does too. */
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

/* `base` to the power `power` for whole numbers of up to 64 bits. */
int64_t math_power(int64_t base, int64_t power, int64_t is_signed, int64_t bits,
                      const char *message) {
    if (is_signed && power < 0) {
        math_stop("a whole number has no power below 0");
    }
    math_wide wide_base = is_signed ? (math_wide)(__int128)base : (math_wide)(uint64_t)base;
    return (int64_t)math_power_wide(wide_base, (math_wide)(uint64_t)power, is_signed, bits,
                                       message);
}

/* The product of 2 whole numbers of 128 bits with no sign at `out`, and 1
   when it does not fit 128 bits. The check is written out, the helper the
   C compiler has for it is not in the system library of every machine. */
static int math_times(math_wide first, math_wide second, math_wide *out) {
    *out = first * second;
    return first != 0 && second > ~(math_wide)0 / first;
}

enum { WIDE_ADD = 0, WIDE_SUBTRACT = 1, WIDE_MULTIPLY = 2, WIDE_DIVIDE = 3, WIDE_REST = 4, WIDE_POWER = 5 };

/* A sign between 2 whole numbers of 128 bits. The result goes to `out`.
   One that leaves the type stops the program with `message`. */
void math_wide_operator(int64_t op, int64_t is_signed, const uint64_t *left, const uint64_t *right,
                       uint64_t *out, const char *message) {
    math_wide first = ((math_wide)left[1] << 64) | left[0];
    math_wide second = ((math_wide)right[1] << 64) | right[0];
    math_wide result = 0;
    int over = 0;
    if ((op == WIDE_DIVIDE || op == WIDE_REST) && second == 0) {
        math_stop("division by 0");
    }
    if (is_signed) {
        __int128 a = (__int128)first;
        __int128 b = (__int128)second;
        __int128 made = 0;
        __int128 least = (__int128)((math_wide)1 << 127);
        switch (op) {
        case WIDE_ADD:
            over = __builtin_add_overflow(a, b, &made);
            break;
        case WIDE_SUBTRACT:
            over = __builtin_sub_overflow(a, b, &made);
            break;
        case WIDE_MULTIPLY: {
            /* The sizes are multiplied, and the product gets the sign.
               Below 0 the type holds 1 more than above. */
            int negative = (a < 0) != (b < 0);
            math_wide size = 0;
            over = math_times(a < 0 ? -first : first, b < 0 ? -second : second, &size);
            over = over || size > ((math_wide)1 << 127) - (negative ? 0 : 1);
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
        result = (math_wide)made;
    } else {
        switch (op) {
        case WIDE_ADD:
            over = __builtin_add_overflow(first, second, &result);
            break;
        case WIDE_SUBTRACT:
            over = __builtin_sub_overflow(first, second, &result);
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

/* A whole number of 128 bits with its bits moved up or down by `by`,
   which is below 128. With a sign the bits that come in from the top are
   the sign. */
void math_wide_shift(int64_t up, int64_t is_signed, const uint64_t *value, uint64_t by,
                        uint64_t *out) {
    math_wide moved = ((math_wide)value[1] << 64) | value[0];
    if (up) {
        moved <<= by;
    } else if (is_signed) {
        moved = (math_wide)((__int128)moved >> by);
    } else {
        moved >>= by;
    }
    out[0] = (uint64_t)moved;
    out[1] = (uint64_t)(moved >> 64);
}

/* A whole number of 128 bits as the nearest real. */
double math_wide_to_real(uint64_t low, uint64_t high, int64_t is_signed) {
    math_wide value = ((math_wide)high << 64) | low;
    return is_signed ? (double)(__int128)value : (double)value;
}

/* A real as a whole number of 128 bits at `out`, with what stands behind
   its dot dropped. One that does not fit stops the program with
   `message`. */
void math_real_to_wide(double value, int64_t is_signed, uint64_t *out, const char *message) {
    double whole = trunc(value);
    /* 2 to the power 127 and 128, which a double holds exactly. */
    double top = is_signed ? 0x1p127 : 0x1p128;
    double bottom = is_signed ? -0x1p127 : 0.0;
    if (!(whole >= bottom && whole < top)) {
        math_stop(message);
    }
    math_wide result = is_signed ? (math_wide)(__int128)whole : (math_wide)whole;
    out[0] = (uint64_t)result;
    out[1] = (uint64_t)(result >> 64);
}

/* An index that is a real, which has to be a whole number. */
int64_t math_real_index(double index) {
    if (index != floor(index) || !(index >= -9e18 && index <= 9e18)) {
        char message[96];
        snprintf(message, sizeof message, "the index %g is no whole number", index);
        math_stop(message);
    }
    return (int64_t)index;
}

/* The hash of a whole number of 128 bits, its low half first. */
static uint64_t math_hash_wide(unsigned __int128 value) {
    uint64_t low = math_hash_bits(MATH_HASH_START, (uint64_t)value);
    return math_hash_bits(low, (uint64_t)(value >> 64));
}

/* The hash of a number, the same as the one a dictionary gives a key of
   its type. */
uint64_t R_hash(double value) {
    return math_hash_real(MATH_HASH_START, value);
}

uint64_t F32_hash(float value) {
    return math_hash_real(MATH_HASH_START, (double)value);
}

uint64_t Z_hash(int64_t value) {
    return math_hash_bits(MATH_HASH_START, (uint64_t)value);
}

uint64_t N_hash(uint64_t value) {
    return math_hash_bits(MATH_HASH_START, value);
}

uint64_t I8_hash(int8_t value) {
    return math_hash_bits(MATH_HASH_START, (uint64_t)(uint8_t)value);
}

uint64_t I16_hash(int16_t value) {
    return math_hash_bits(MATH_HASH_START, (uint64_t)(uint16_t)value);
}

uint64_t I32_hash(int32_t value) {
    return math_hash_bits(MATH_HASH_START, (uint64_t)(uint32_t)value);
}

uint64_t I128_hash(__int128 value) {
    return math_hash_wide((unsigned __int128)value);
}

uint64_t U8_hash(uint8_t value) {
    return math_hash_bits(MATH_HASH_START, value);
}

uint64_t U16_hash(uint16_t value) {
    return math_hash_bits(MATH_HASH_START, value);
}

uint64_t U32_hash(uint32_t value) {
    return math_hash_bits(MATH_HASH_START, value);
}

uint64_t U128_hash(unsigned __int128 value) {
    return math_hash_wide(value);
}
