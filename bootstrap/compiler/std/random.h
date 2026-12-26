#ifndef HILEN_RANDOM_H
#define HILEN_RANDOM_H

#include "abi.h"
#include <stdint.h>

HILEN_CALL void hilen_seed(uint64_t start);
HILEN_CALL double hilen_random();

#endif
