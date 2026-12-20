#define _WIN32_WINNT 0x0A00
#define NTDDI_VERSION 0x0A000006
#include <windows.h>
#include <psapi.h>
#include <io.h>
#include <fcntl.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <stdatomic.h>

#include "hilen_machine.h"
#include "time.h"

static double file_seconds(FILETIME value) {
    ULARGE_INTEGER ticks = {.LowPart = value.dwLowDateTime, .HighPart = value.dwHighDateTime};
    return ticks.QuadPart / 1e7;
}

HILEN_CALL MachineSample *hl_sample(void) {
    MachineSample *sample = calloc(1, sizeof *sample);
    if (!sample) return NULL;
    MEMORYSTATUSEX memory = {.dwLength = sizeof memory};
    PROCESS_MEMORY_COUNTERS counters = {.cb = sizeof counters};
    FILETIME created, exited, kernel, user;
    HANDLE process = GetCurrentProcess();
    if (!GlobalMemoryStatusEx(&memory) || !GetProcessMemoryInfo(process, &counters, sizeof counters) ||
        !GetProcessTimes(process, &created, &exited, &kernel, &user)) {
        free(sample);
        return NULL;
    }
    strcpy(sample->os, "Windows");
#if defined(__aarch64__)
    strcpy(sample->architecture, "arm64");
#else
    strcpy(sample->architecture, "x86_64");
#endif
    DWORD size = sizeof sample->model;
    RegGetValueA(HKEY_LOCAL_MACHINE, "HARDWARE\\DESCRIPTION\\System\\CentralProcessor\\0",
                 "ProcessorNameString", RRF_RT_REG_SZ, NULL, sample->model, &size);
    size = sizeof sample->version;
    RegGetValueA(HKEY_LOCAL_MACHINE, "SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion",
                 "CurrentBuildNumber", RRF_RT_REG_SZ, NULL, sample->version, &size);
    sample->logical = GetActiveProcessorCount(ALL_PROCESSOR_GROUPS);
    size = 0;
    GetLogicalProcessorInformationEx(RelationProcessorCore, NULL, &size);
    unsigned char *cores = malloc(size);
    if (cores && GetLogicalProcessorInformationEx(RelationProcessorCore, (void *)cores, &size)) {
        for (DWORD pos = 0; pos < size;) {
            SYSTEM_LOGICAL_PROCESSOR_INFORMATION_EX *record = (void *)(cores + pos);
            if (!record->Size || record->Size > size - pos) break;
            sample->physical++;
            pos += record->Size;
        }
    }
    free(cores);
    sample->total = memory.ullTotalPhys;
    sample->available = sample->free = memory.ullAvailPhys;
    sample->resident = counters.WorkingSetSize;
    sample->uptime = GetTickCount64() / 1000.0;
    sample->cpu = file_seconds(kernel) + file_seconds(user);
    sample->sampled = hilen_clock();
    return sample;
}

HILEN_CALL void hl_sample_free(MachineSample *sample) { free(sample); }
HILEN_CALL int32_t hl_getpid(void) { return GetCurrentProcessId(); }
HILEN_CALL int32_t hl_isatty(int32_t fd) { return _isatty(fd) != 0; }

static DWORD account(bool group, char *name, DWORD size) {
    HANDLE token = nullptr;
    if (!OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &token)) return 0;
    TOKEN_INFORMATION_CLASS kind = group ? TokenPrimaryGroup : TokenUser;
    DWORD length = 0, id = 0;
    GetTokenInformation(token, kind, NULL, 0, &length);
    void *info = malloc(length);
    if (info && GetTokenInformation(token, kind, info, length, &length)) {
        PSID sid = group ? ((TOKEN_PRIMARY_GROUP *)info)->PrimaryGroup : ((TOKEN_USER *)info)->User.Sid;
        BYTE count = *GetSidSubAuthorityCount(sid);
        if (count) id = *GetSidSubAuthority(sid, count - 1);
        if (name) {
            SID_NAME_USE use = 0;
            char domain[256] = {};
            DWORD domain_size = sizeof domain;
            if (!LookupAccountSidA(NULL, sid, name, &size, domain, &domain_size, &use)) name[0] = 0;
        }
    }
    free(info);
    CloseHandle(token);
    return id;
}

HILEN_CALL uint32_t hl_getuid(void) { return account(false, NULL, 0); }
HILEN_CALL uint32_t hl_getgid(void) { return account(true, NULL, 0); }
HILEN_CALL const char *hl_account(int32_t group) {
    static thread_local char name[512] = {};
    name[0] = 0;
    account(group, name, sizeof name);
    return name;
}

HILEN_CALL int32_t hl_setenv(const char *name, const char *value, int32_t replace) {
    if (!*name || strchr(name, '=')) return -1;
    return !replace && getenv(name) ? 0 : _putenv_s(name, value);
}

HILEN_CALL int32_t hl_unsetenv(const char *name) { return hl_setenv(name, "", true); }

HILEN_CALL bool hl_executable(const char *path) {
    DWORD type = 0;
    return GetBinaryTypeA(path, &type) != 0;
}

static volatile LONG signal_number = 0;
static SRWLOCK signal_lock = SRWLOCK_INIT;
static bool watching = false;

static BOOL WINAPI on_shutdown(DWORD event) {
    InterlockedExchange(&signal_number, event == CTRL_C_EVENT ? 2 : 15);
    return TRUE;
}

HILEN_CALL int32_t hl_watch_shutdown(void) {
    AcquireSRWLockExclusive(&signal_lock);
    if (!watching) {
        InterlockedExchange(&signal_number, 0);
        watching = SetConsoleCtrlHandler(on_shutdown, TRUE);
    }
    bool ok = watching;
    ReleaseSRWLockExclusive(&signal_lock);
    return ok ? 0 : -1;
}

HILEN_CALL int32_t hl_shutdown_signal(void) { return InterlockedCompareExchange(&signal_number, 0, 0); }

HILEN_CALL void hl_restore_signals(void) {
    AcquireSRWLockExclusive(&signal_lock);
    if (watching && SetConsoleCtrlHandler(on_shutdown, FALSE)) watching = false;
    ReleaseSRWLockExclusive(&signal_lock);
}

HILEN_CALL int32_t hl_dimension(int32_t fd, int32_t width) {
    CONSOLE_SCREEN_BUFFER_INFO info = {};
    if (!GetConsoleScreenBufferInfo((HANDLE)_get_osfhandle(fd), &info)) return -1;
    return width ? info.srWindow.Right - info.srWindow.Left + 1 : info.srWindow.Bottom - info.srWindow.Top + 1;
}

static SRWLOCK mode_lock = SRWLOCK_INIT;
static bool raw, registered;
static DWORD saved = 0;

static void restore(void) {
    if (raw && SetConsoleMode(GetStdHandle(STD_INPUT_HANDLE), saved)) raw = false;
}

HILEN_CALL bool hl_terminal_raw(int32_t enable) {
    AcquireSRWLockExclusive(&mode_lock);
    HANDLE in = GetStdHandle(STD_INPUT_HANDLE);
    if (!enable) restore();
    else if (!raw && GetConsoleMode(in, &saved)) {
        if (!registered) registered = atexit(restore) == 0;
        DWORD mask = ENABLE_ECHO_INPUT | ENABLE_LINE_INPUT | ENABLE_PROCESSED_INPUT;
        raw = registered && SetConsoleMode(in, (saved & ~mask) | ENABLE_VIRTUAL_TERMINAL_INPUT);
    }
    bool ok = raw == !!enable;
    ReleaseSRWLockExclusive(&mode_lock);
    return ok;
}

HILEN_CALL int32_t hl_key(int32_t timeout) {
    HANDLE in = GetStdHandle(STD_INPUT_HANDLE);
    ULONGLONG end = GetTickCount64() + (timeout > 0 ? timeout : 0);
    for (;;) {
        ULONGLONG now = GetTickCount64();
        DWORD wait = timeout < 0 ? INFINITE : end > now ? (DWORD)(end - now) : 0;
        DWORD ready = WaitForSingleObject(in, wait);
        if (ready == WAIT_TIMEOUT) return -2;
        INPUT_RECORD event = {};
        DWORD count = 0;
        if (ready != WAIT_OBJECT_0 || !ReadConsoleInputA(in, &event, 1, &count) || !count) return -1;
        if (event.EventType == KEY_EVENT && event.Event.KeyEvent.bKeyDown && event.Event.KeyEvent.uChar.AsciiChar)
            return (unsigned char)event.Event.KeyEvent.uChar.AsciiChar;
    }
}

HILEN_CALL const char *hl_background(int32_t timeout) {
    static thread_local char rgb[32] = {};
    CONSOLE_SCREEN_BUFFER_INFOEX info = {.cbSize = sizeof info};
    if (!GetConsoleScreenBufferInfoEx(GetStdHandle(STD_OUTPUT_HANDLE), &info)) return "";
    COLORREF color = info.ColorTable[(info.wAttributes >> 4) & 15];
    snprintf(rgb, sizeof rgb, "%04x/%04x/%04x", GetRValue(color) * 257, GetGValue(color) * 257, GetBValue(color) * 257);
    return rgb;
}

typedef struct HilenPty {
    atomic_int refs;
    HPCON console;
    int input, output;
} HilenPty;

HILEN_CALL HilenPty *hl_pty_open(void) {
    HANDLE read_end = NULL, write_end = NULL, input = NULL, output = NULL;
    HilenPty *pty = calloc(1, sizeof *pty);
    if (!pty) return NULL;
    pty->refs = 1;
    pty->input = pty->output = -1;
    bool ok = CreatePipe(&read_end, &input, NULL, 0) && CreatePipe(&output, &write_end, NULL, 0);
    if (ok) ok = SUCCEEDED(CreatePseudoConsole((COORD){80, 25}, read_end, write_end, 0, &pty->console));
    if (read_end) CloseHandle(read_end);
    if (write_end) CloseHandle(write_end);
    if (ok) {
        pty->input = _open_osfhandle((intptr_t)input, _O_BINARY | _O_WRONLY);
        pty->output = _open_osfhandle((intptr_t)output, _O_BINARY | _O_RDONLY);
    }
    if (pty->input >= 0 && pty->output >= 0) return pty;
    if (pty->input < 0 && input) CloseHandle(input);
    if (pty->output < 0 && output) CloseHandle(output);
    hl_pty_drop(pty);
    return NULL;
}

HILEN_CALL void hl_pty_retain(HilenPty *pty) { pty->refs++; }

HILEN_CALL void hl_pty_drop(HilenPty *pty) {
    if (pty->refs-- != 1) return;
    if (pty->input >= 0) _close(pty->input);
    if (pty->output >= 0) _close(pty->output);
    if (pty->console) ClosePseudoConsole(pty->console);
    free(pty);
}

HILEN_CALL int32_t hl_pty_fd(HilenPty *pty, int32_t slave) {
    // ConPTY exposes separate input and output pipes and no slave descriptor.
    return slave ? -1 : pty->output;
}

HILEN_CALL int64_t hl_pty_read(HilenPty *pty, uint8_t *data, size_t count, int32_t timeout) {
    HANDLE pipe = (HANDLE)_get_osfhandle(pty->output);
    ULONGLONG start = GetTickCount64();
    for (;;) {
        DWORD available = 0;
        if (!PeekNamedPipe(pipe, NULL, 0, NULL, &available, NULL)) return -1;
        if (available) return _read(pty->output, data, count < available ? (unsigned)count : available);
        if (timeout >= 0 && GetTickCount64() - start >= (DWORD)timeout) return 0;
        Sleep(1);
    }
}

HILEN_CALL int64_t hl_pty_write(HilenPty *pty, const uint8_t *data, size_t count) {
    return _write(pty->input, data, count > INT_MAX ? INT_MAX : (unsigned)count);
}
