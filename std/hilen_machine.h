#ifndef HILEN_MACHINE_H
#define HILEN_MACHINE_H

#include "abi.h"
#include <stdint.h>
#include <stddef.h>

typedef struct MachineSample {
    char os[256], version[256], architecture[256], model[256];
    int64_t logical, physical, total, free, available, resident;
    double uptime, cpu, sampled;
} MachineSample;

HILEN_CALL int32_t hl_getpid(void);
HILEN_CALL uint32_t hl_getuid(void);
HILEN_CALL uint32_t hl_getgid(void);
HILEN_CALL int32_t hl_setenv(const char* name, const char* value, int32_t replace);
HILEN_CALL int32_t hl_unsetenv(const char* name);
HILEN_CALL int32_t hl_isatty(int32_t fd);

HILEN_CALL MachineSample* hl_sample();
HILEN_CALL void hl_sample_free(MachineSample* s);
static inline const char* hl_os(MachineSample* s) { return s->os; }
static inline const char* hl_version(MachineSample* s) { return s->version; }
static inline const char* hl_architecture(MachineSample* s) { return s->architecture; }
static inline const char* hl_cpu_model(MachineSample* s) { return s->model; }
static inline int64_t hl_logical(MachineSample* s) { return s->logical; }
static inline int64_t hl_physical(MachineSample* s) { return s->physical; }
static inline int64_t hl_memory_total(MachineSample* s) { return s->total; }
static inline int64_t hl_memory_free(MachineSample* s) { return s->free; }
static inline int64_t hl_memory_available(MachineSample* s) { return s->available; }
static inline int64_t hl_resident(MachineSample* s) { return s->resident; }
static inline double hl_uptime(MachineSample* s) { return s->uptime; }
static inline double hl_cpu_seconds(MachineSample* s) { return s->cpu; }
static inline double hl_sample_time(MachineSample* s) { return s->sampled; }

HILEN_CALL int32_t hl_watch_shutdown();
HILEN_CALL int32_t hl_shutdown_signal();
HILEN_CALL void hl_restore_signals();

#ifndef HILEN_APP_VERSION
#define HILEN_APP_VERSION ""
#define HILEN_COMPILER_VERSION "hl-1"
#endif
#ifndef HILEN_APP_BUNDLE_ID
#define HILEN_APP_BUNDLE_ID ""
#define HILEN_APP_TEAM_ID ""
#define HILEN_APP_BUILD_NUMBER ""
#endif
#define hl_build_version() HILEN_APP_VERSION
#define hl_build_bundle_id() HILEN_APP_BUNDLE_ID
#define hl_build_team_id() HILEN_APP_TEAM_ID
#define hl_build_number() HILEN_APP_BUILD_NUMBER
#define hl_build_time() __DATE__ " " __TIME__
#define hl_build_compiler() HILEN_COMPILER_VERSION

HILEN_CALL const char* hl_env_at(int64_t index);
#ifdef __wasm__
uint32_t getuid(void);
uint32_t getgid(void);
#endif
HILEN_CALL bool hl_executable(const char* path);
HILEN_CALL const char* hl_account(int32_t group);
HILEN_CALL int32_t hl_dimension(int32_t fd, int32_t width);
HILEN_CALL bool hl_terminal_raw(int32_t enable);
HILEN_CALL int32_t hl_key(int32_t timeout);
HILEN_CALL const char* hl_background(int32_t timeout);

HILEN_CALL int64_t hl_char_properties(int64_t code);
HILEN_CALL int64_t hl_decomposition(int64_t index);
HILEN_CALL int64_t hl_composition(int64_t first, int64_t second);
HILEN_CALL int64_t hl_zone_id(const char* name);
HILEN_CALL int64_t hl_zone_field(int64_t id, int64_t field);
HILEN_CALL int64_t hl_zone_change(int64_t index);
HILEN_CALL int64_t hl_zone_offset(int64_t index);
typedef struct HilenPty HilenPty;
HILEN_CALL HilenPty* hl_pty_open(void);
HILEN_CALL void hl_pty_drop(HilenPty* pty);
HILEN_CALL void hl_pty_retain(HilenPty* pty);
HILEN_CALL int32_t hl_pty_fd(HilenPty* pty, int32_t slave);
HILEN_CALL int64_t hl_pty_read(HilenPty* pty, uint8_t* data, size_t count, int32_t timeout);
HILEN_CALL int64_t hl_pty_write(HilenPty* pty, const uint8_t* data, size_t count);

typedef struct TerminalPty {
    _Atomic unsigned refs;
    int fd;
    int32_t pid;
    int status;
} TerminalPty;

HILEN_CALL const char* hl_pty_child_error(void);
HILEN_CALL TerminalPty* hl_pty_child_launch(int32_t master, int32_t slave, const char *folder,
                               const uint8_t *args, size_t args_count,
                               const uint8_t *names, size_t names_count,
                               int32_t columns, int32_t rows);
HILEN_CALL void hl_pty_child_retain(TerminalPty *pty);
HILEN_CALL void hl_pty_child_drop(TerminalPty *pty);
HILEN_CALL int64_t hl_pty_child_read(TerminalPty *pty, uint8_t *buffer, size_t size, int32_t wait);
HILEN_CALL int64_t hl_pty_child_write(TerminalPty *pty, const uint8_t *bytes, size_t size, int64_t offset);
HILEN_CALL int32_t hl_pty_child_resize(TerminalPty *pty, int32_t columns, int32_t rows,
                            int32_t width, int32_t height);
HILEN_CALL int32_t hl_pty_child_status(TerminalPty *pty);
HILEN_CALL int32_t hl_pty_child_pid(TerminalPty *pty);

HILEN_CALL int64_t hl_local_zone(int64_t stamp);
HILEN_CALL const char* hl_date_format(int64_t stamp, int64_t zone, const char* format);

typedef struct HilenVolume {
    char *source, *mount, *format;
    int64_t total, available;
    uint64_t device;
    bool read_only;
    struct HilenVolume* next;
} HilenVolume;
HILEN_CALL HilenVolume* hl_volumes(void);
HILEN_CALL HilenVolume* hl_volume_next(HilenVolume* v);
static inline const char* hl_volume_source(HilenVolume* v) { return v->source; }
static inline const char* hl_volume_mount(HilenVolume* v) { return v->mount; }
static inline const char* hl_volume_format(HilenVolume* v) { return v->format; }
static inline int64_t hl_volume_total(HilenVolume* v) { return v->total; }
static inline int64_t hl_volume_available(HilenVolume* v) { return v->available; }
static inline uint64_t hl_volume_device(HilenVolume* v) { return v->device; }
static inline bool hl_volume_read_only(HilenVolume* v) { return v->read_only; }
#endif
