#include "hilen_machine.h"

MachineSample *hl_sample() { return nullptr; }
void hl_sample_free(MachineSample *s) {}

int32_t hl_watch_shutdown() { return -1; }
int32_t hl_shutdown_signal() { return 0; }
void hl_restore_signals() {}

uint32_t getuid(void) { return 0; }
uint32_t getgid(void) { return 0; }
const char *hl_account(int32_t group) { return ""; }
bool hl_executable(const char *path) { return false; }

int32_t hl_dimension(int32_t fd, int32_t width) { return -1; }
bool hl_terminal_raw(int32_t enable) { return false; }
int32_t hl_key(int32_t timeout) { return -1; }
const char *hl_background(int32_t timeout) { return ""; }

HilenPty *hl_pty_open(void) { return nullptr; }
void hl_pty_retain(HilenPty *pty) {}
void hl_pty_drop(HilenPty *pty) {}
int32_t hl_pty_fd(HilenPty *pty, int32_t slave) { return -1; }
int64_t hl_pty_read(HilenPty *pty, uint8_t *data, size_t count, int32_t timeout) { return -1; }
int64_t hl_pty_write(HilenPty *pty, const uint8_t *data, size_t count) { return -1; }

// The answers of a machine with no ICU.
int64_t hl_named_zone(int64_t stamp, const char *name) { return INT64_MAX; }
int64_t hl_from_named_local(int64_t wall, const char *name) { return INT64_MAX; }
int64_t hl_unicode(const uint8_t *input, size_t count, int32_t form, uint8_t *output, size_t size) { return -1; }
