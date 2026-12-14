#ifndef MATH_STD_H
#define MATH_STD_H

#if defined(__clang__)
#pragma clang diagnostic ignored "-Wincompatible-library-redeclaration"
#pragma clang diagnostic ignored "-Wbuiltin-requires-header"
#elif defined(__GNUC__)
#pragma GCC diagnostic ignored "-Wbuiltin-declaration-mismatch"
#endif

#include <stddef.h>
#include <stdckdint.h>
#include <stdint.h>

#include "array.h"
#include "dictionary.h"
#include "file.h"
#include "function.h"
#include "heap.h"
#include "number.h"
#include "option.h"
#include "print.h"
#include "random.h"
#include "result.h"
#include "system.h"
#include "test.h"
#include "text.h"
#include "time.h"

#endif
