#ifndef MATH_STD_H
#define MATH_STD_H

/* glibc shows the POSIX functions of its headers only when the C asks for
   them, which `-std=c23` does not. Every C of a program includes this
   header first. */
#define _DEFAULT_SOURCE

#include <stdatomic.h>
#include <stddef.h>
#include <stdckdint.h>
#include <stdint.h>

#include "array.h"
#include "callbacks.h"
#include "dictionary.h"
#include "file.h"
#include "function.h"
#include "heap.h"
#include "number.h"
#include "option.h"
#include "print.h"
#include "process.h"
#include "random.h"
#include "result.h"
#include "system.h"
#include "test.h"
#include "text.h"
#include "time.h"
#include "thread.h"

#include "consts.math.h"
#include "functions.math.h"
#include "complex.math.h"
#include "option.math.h"
#include "result.math.h"
#include "heap.math.h"
#include "time.math.h"
#include "text.math.h"
#include "array.math.h"
#include "dictionary.math.h"
#include "number.math.h"
#include "random.math.h"
#include "system.math.h"
#include "file.math.h"
#include "sqlite.math.h"
#include "json.math.h"
#include "thread.math.h"
#include "cli.math.h"

#endif
