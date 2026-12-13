#ifndef MATH_NUMBER_H
#define MATH_NUMBER_H

#include <stdint.h>

typedef unsigned __int128 math_wide;

double math_rest(double value, double by);
int64_t math_power(int64_t base, int64_t power, int64_t is_signed, int64_t bits,
                   const char *message);
void math_wide_operator(int64_t op, int64_t is_signed, const uint64_t *left,
                        const uint64_t *right, uint64_t *out, const char *message);
void math_wide_shift(int64_t up, int64_t is_signed, const uint64_t *value, uint64_t by,
                     uint64_t *out);
double math_wide_to_real(uint64_t low, uint64_t high, int64_t is_signed);
void math_real_to_wide(double value, int64_t is_signed, uint64_t *out, const char *message);
int64_t math_real_index(double index);

uint64_t R_hash(double value);
uint64_t F32_hash(float value);
uint64_t Z_hash(int64_t value);
uint64_t N_hash(uint64_t value);
uint64_t I8_hash(int8_t value);
uint64_t I16_hash(int16_t value);
uint64_t I32_hash(int32_t value);
uint64_t I128_hash(__int128 value);
uint64_t U8_hash(uint8_t value);
uint64_t U16_hash(uint16_t value);
uint64_t U32_hash(uint32_t value);
uint64_t U128_hash(unsigned __int128 value);

#endif
