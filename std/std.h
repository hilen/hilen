#ifndef HILEN_STD_H
#define HILEN_STD_H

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
#include "hilen_net.h"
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

#include "consts.hl.h"
#include "functions.hl.h"
#include "complex.hl.h"
#include "option.hl.h"
#include "result.hl.h"
#include "heap.hl.h"
#include "time.hl.h"
#include "text.hl.h"
#include "array.hl.h"
#include "dictionary.hl.h"
#include "number.hl.h"
#include "random.hl.h"
#include "system.hl.h"
#include "file.hl.h"
#include "sqlite.hl.h"
#include "json.hl.h"
#include "toml.hl.h"
#include "thread.hl.h"
#include "cli.hl.h"
#include "socket.hl.h"
#include "net.hl.h"

#endif
