#ifndef MATH_STD_H
#define MATH_STD_H

/* The C of a program writes the heads of `import C` itself. They say how
   Math calls these functions, which can differ from the headers of C, so
   the C compiler is not asked to compare. */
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
