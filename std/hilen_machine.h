#ifndef HILEN_MACHINE_H
#define HILEN_MACHINE_H

#include <stdint.h>
#include <stddef.h>
#include <stdlib.h>

typedef struct MachineSample {
    char os[256], version[256], architecture[256], model[256];
    int64_t logical, physical, total, free, available, resident;
    double uptime, cpu, sampled;
} MachineSample;

MachineSample *hl_sample();
static inline void hl_sample_free(MachineSample *s) { free(s); }
static inline const char *hl_os(MachineSample *s) { return s->os; }
static inline const char *hl_version(MachineSample *s) { return s->version; }
static inline const char *hl_architecture(MachineSample *s) { return s->architecture; }
static inline const char *hl_cpu_model(MachineSample *s) { return s->model; }
static inline int64_t hl_logical(MachineSample *s) { return s->logical; }
static inline int64_t hl_physical(MachineSample *s) { return s->physical; }
static inline int64_t hl_memory_total(MachineSample *s) { return s->total; }
static inline int64_t hl_memory_free(MachineSample *s) { return s->free; }
static inline int64_t hl_memory_available(MachineSample *s) { return s->available; }
static inline int64_t hl_resident(MachineSample *s) { return s->resident; }
static inline double hl_uptime(MachineSample *s) { return s->uptime; }
static inline double hl_cpu_seconds(MachineSample *s) { return s->cpu; }
static inline double hl_sample_time(MachineSample *s) { return s->sampled; }

int32_t hl_watch_shutdown();
int32_t hl_shutdown_signal();
void hl_restore_signals();

#ifndef HILEN_APP_VERSION
#define HILEN_APP_VERSION ""
#define HILEN_COMPILER_VERSION "standalone-1"
#endif
#define hl_build_version() HILEN_APP_VERSION
#define hl_build_time() __DATE__ " " __TIME__
#define hl_build_compiler() HILEN_COMPILER_VERSION

const char *hl_env_at(int64_t index);
#ifdef __wasm__
uint32_t getuid(void);
uint32_t getgid(void);
#endif
bool hl_executable(const char *path);
const char *hl_account(bool group);
int32_t hl_dimension(int32_t fd, bool width);
bool hl_terminal_raw(bool enable);
int32_t hl_key(int32_t timeout);
const char *hl_background(int32_t timeout);

int64_t hl_date_part(const char *input, bool offset);
int64_t hl_unicode(const uint8_t *input, size_t count, int32_t form, uint8_t *output, size_t size);
int64_t hl_named_zone(int64_t stamp, const char *name);
int64_t hl_from_named_local(int64_t wall, const char *name);
typedef struct HilenPty HilenPty;
HilenPty *hl_pty_open(void);
void hl_pty_drop(HilenPty *pty);
void hl_pty_retain(HilenPty *pty);
int32_t hl_pty_fd(HilenPty *pty, bool slave);
int64_t hl_pty_read(HilenPty *pty, uint8_t *data, size_t count, int32_t timeout);
int64_t hl_pty_write(HilenPty *pty, const uint8_t *data, size_t count);
int64_t hl_local_zone(int64_t stamp);
const char *hl_date_format(int64_t stamp, int64_t zone, const char *format);
#endif
