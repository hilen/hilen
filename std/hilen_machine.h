#ifndef HILEN_MACHINE_H
#define HILEN_MACHINE_H

#include <stdint.h>

typedef struct MachineSample {
    char os[256], version[256], architecture[256], model[256];
    int64_t logical, physical, total, free, available, resident;
    double uptime, cpu, sampled;
} MachineSample;

MachineSample *hl_sample();
void hl_sample_free(MachineSample *sample);
const char *hl_os(MachineSample *sample);
const char *hl_version(MachineSample *sample);
const char *hl_architecture(MachineSample *sample);
const char *hl_cpu_model(MachineSample *sample);
int64_t hl_logical(MachineSample *sample);
int64_t hl_physical(MachineSample *sample);
int64_t hl_memory_total(MachineSample *sample);
int64_t hl_memory_free(MachineSample *sample);
int64_t hl_memory_available(MachineSample *sample);
int64_t hl_resident(MachineSample *sample);
double hl_uptime(MachineSample *sample);
double hl_cpu_seconds(MachineSample *sample);
double hl_sample_time(MachineSample *sample);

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

#endif
