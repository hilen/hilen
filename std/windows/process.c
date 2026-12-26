#include <windows.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <stdatomic.h>
#include "memory.h"
#include "process.h"

typedef struct HilenChild {
    _Atomic size_t refs;
    HANDLE process, streams[3];
    DWORD id;
    bool detached;
    SRWLOCK input;
} HilenChild;

static thread_local DWORD child_error = 0;

HILEN_CALL const char *hl_child_error(void) {
    static thread_local char reason[512] = {};
    if (!FormatMessageA(FORMAT_MESSAGE_FROM_SYSTEM | FORMAT_MESSAGE_IGNORE_INSERTS, NULL,
                        child_error, 0, reason, sizeof reason, NULL))
        snprintf(reason, sizeof reason, "Windows process error %lu", child_error);
    return reason;
}

static wchar_t *wide(const char *text, int length) {
    int size = MultiByteToWideChar(CP_UTF8, MB_ERR_INVALID_CHARS, text, length, NULL, 0);
    if (!size) return NULL;
    wchar_t *result = calloc(size + 1, sizeof *result);
    if (!result) hilen_stop("out of memory");
    MultiByteToWideChar(CP_UTF8, MB_ERR_INVALID_CHARS, text, length, result, size);
    return result;
}

static void quote(hilen_bytes *line, const char *value) {
    if (line->length) hilen_add_bytes(line, " ", 1);
    hilen_add_bytes(line, "\"", 1);
    for (;;) {
        size_t slashes = 0;
        while (*value == '\\') { slashes++; value++; }
        if (*value == '"' || !*value) slashes *= 2;
        if (*value == '"') slashes++;
        for (size_t i = 0; i < slashes; i++) hilen_add_bytes(line, "\\", 1);
        if (!*value) break;
        hilen_add_bytes(line, value++, 1);
    }
    hilen_add_bytes(line, "\"", 1);
}

static wchar_t *environment(const char *vars, size_t size) {
    LPWCH source = GetEnvironmentStringsW();
    if (!source) return NULL;
    wchar_t *changes = wide(vars, (int)size);
    if (!changes) { FreeEnvironmentStringsW(source); return NULL; }
    hilen_bytes block = {};
    for (wchar_t *p = source; *p; p += wcslen(p) + 1) {
        bool keep = true;
        for (wchar_t *v = changes; *v; v += wcslen(v) + 1) {
            size_t n = wcscspn(v, L"=");
            if (!_wcsnicmp(v, p, n) && p[n] == L'=') { keep = false; break; }
        }
        if (keep) hilen_add_bytes(&block, (char *)p, (wcslen(p) + 1) * sizeof *p);
    }
    for (wchar_t *v = changes; *v; v += wcslen(v) + 1)
        if (wcschr(v, L'=')) hilen_add_bytes(&block, (char *)v, (wcslen(v) + 1) * sizeof *v);
    hilen_add_bytes(&block, (char *)L"\0", 2 * sizeof(wchar_t));
    FreeEnvironmentStringsW(source);
    free(changes);
    return (wchar_t *)block.bytes;
}

static HANDLE redirect(const char *path, int index, HANDLE *parent) {
    SECURITY_ATTRIBUTES security = {.nLength = sizeof security, .bInheritHandle = TRUE};
    HANDLE child = NULL;
    if (!strcmp(path, "pipe")) {
        if (!CreatePipe(index ? parent : &child, index ? &child : parent, &security, 65536)) return NULL;
        if (!SetHandleInformation(*parent, HANDLE_FLAG_INHERIT, 0)) { CloseHandle(child); return NULL; }
        return child;
    }
    if (!strcmp(path, "inherit")) {
        HANDLE current = GetCurrentProcess();
        HANDLE stream = GetStdHandle(index == 0 ? STD_INPUT_HANDLE : index == 1 ? STD_OUTPUT_HANDLE : STD_ERROR_HANDLE);
        if (stream && stream != INVALID_HANDLE_VALUE) {
            if (!DuplicateHandle(current, stream, current, &child, 0, TRUE, DUPLICATE_SAME_ACCESS)) return NULL;
            return child;
        }
        path = "null";
    }
    bool discard = !strcmp(path, "null");
    wchar_t *file = wide(discard ? "NUL" : path, -1);
    if (!file) return NULL;
    child = CreateFileW(file, index ? GENERIC_WRITE : GENERIC_READ, FILE_SHARE_READ | FILE_SHARE_WRITE,
                        &security, index && !discard ? CREATE_ALWAYS : OPEN_EXISTING, 0, NULL);
    free(file);
    return child == INVALID_HANDLE_VALUE ? NULL : child;
}

HILEN_CALL HilenChild *hl_child_open(const char *program, const uint8_t *args, size_t count,
                                      const uint8_t *vars, size_t size, const uint8_t *places,
                                      size_t length, int32_t detached) {
    const char *paths[4] = {};
    size_t pos = 0;
    child_error = ERROR_INVALID_PARAMETER;
    if (!*program || (count && args[count-1]) || (size && vars[size-1])) return NULL;
    for (int i = 0; i < 4; i++) {
        if (pos >= length || !memchr(places + pos, 0, length - pos)) return NULL;
        paths[i] = (const char *)places + pos;
        pos += strlen(paths[i]) + 1;
    }
    hilen_bytes line = {};
    quote(&line, program);
    for (size_t i = 0; i < count; i += strlen((const char *)args + i) + 1) quote(&line, (const char *)args + i);
    wchar_t *command = wide(line.bytes, (int)line.length);
    free(line.bytes);
    wchar_t *folder = *paths[0] ? wide(paths[0], -1) : NULL;
    wchar_t *env = size ? environment((const char *)vars, size) : NULL;
    HilenChild *child = calloc(1, sizeof *child);
    if (!child) hilen_stop("out of memory");
    child->refs = 1;
    child->detached = detached;
    HANDLE handles[3] = {};
    STARTUPINFOEXW info = {.StartupInfo = {.cb = sizeof info, .dwFlags = STARTF_USESTDHANDLES}};
    PROCESS_INFORMATION process = {};
    SIZE_T bytes = 0;
    InitializeProcThreadAttributeList(NULL, 1, 0, &bytes);
    info.lpAttributeList = malloc(bytes);
    bool initialized = info.lpAttributeList && InitializeProcThreadAttributeList(info.lpAttributeList, 1, 0, &bytes);
    bool ok = initialized && command && (!*paths[0] || folder) && (!size || env);
    for (int i = 0; ok && i < 3; i++) {
        if (i == 2 && !strcmp(paths[i+1], "stdout")) {
            HANDLE self = GetCurrentProcess();
            ok = DuplicateHandle(self, handles[1], self, &handles[i], 0, TRUE, DUPLICATE_SAME_ACCESS);
        } else {
            handles[i] = redirect(paths[i+1], i, &child->streams[i]);
            ok = handles[i] != NULL;
        }
    }
    info.StartupInfo.hStdInput = handles[0];
    info.StartupInfo.hStdOutput = handles[1];
    info.StartupInfo.hStdError = handles[2];
    DWORD flags = EXTENDED_STARTUPINFO_PRESENT | CREATE_UNICODE_ENVIRONMENT;
    if (detached) flags |= CREATE_NEW_PROCESS_GROUP | DETACHED_PROCESS;
    if (ok) ok = UpdateProcThreadAttribute(info.lpAttributeList, 0, PROC_THREAD_ATTRIBUTE_HANDLE_LIST,
                                            handles, sizeof handles, NULL, NULL);
    if (ok) ok = CreateProcessW(NULL, command, NULL, NULL, TRUE, flags, env, folder, &info.StartupInfo, &process);
    if (!ok) child_error = GetLastError();
    if (initialized) DeleteProcThreadAttributeList(info.lpAttributeList);
    free(info.lpAttributeList);
    free(command);
    free(folder);
    free(env);
    for (int i = 0; i < 3; i++) if (handles[i]) CloseHandle(handles[i]);
    if (!ok) { hl_child_drop(child); return NULL; }
    child->process = process.hProcess;
    child->id = process.dwProcessId;
    CloseHandle(process.hThread);
    return child;
}

HILEN_CALL void hl_child_retain(HilenChild *child) { child->refs++; }
HILEN_CALL int32_t hl_child_id(HilenChild *child) { return child->id; }

HILEN_CALL void hl_child_drop(HilenChild *child) {
    if (!child || child->refs-- != 1) return;
    for (int i = 0; i < 3; i++) if (child->streams[i]) CloseHandle(child->streams[i]);
    if (child->process) {
        if (!child->detached && WaitForSingleObject(child->process, 0) == WAIT_TIMEOUT)
            TerminateProcess(child->process, 137);
        CloseHandle(child->process);
    }
    free(child);
}

HILEN_CALL int32_t hl_child_poll(HilenChild *child) {
    DWORD code = 0;
    if (WaitForSingleObject(child->process, 0) == WAIT_TIMEOUT) return -2;
    if (GetExitCodeProcess(child->process, &code)) return code <= 255 ? (int)code : 1;
    child_error = GetLastError();
    return -1;
}

HILEN_CALL int64_t hl_child_read(HilenChild *child, int32_t errors, uint8_t *data, size_t count) {
    HANDLE pipe = child->streams[errors ? 2 : 1];
    DWORD available, got;
    if (PeekNamedPipe(pipe, NULL, 0, NULL, &available, NULL)) {
        if (!available) return -2;
        if (ReadFile(pipe, data, count < available ? (DWORD)count : available, &got, NULL)) return got;
    }
    child_error = GetLastError();
    return child_error == ERROR_BROKEN_PIPE ? 0 : -1;
}

HILEN_CALL int64_t hl_child_write(HilenChild *child, const uint8_t *data, size_t count, int64_t offset) {
    if (offset < 0 || (size_t)offset > count) { child_error = ERROR_INVALID_PARAMETER; return -1; }
    AcquireSRWLockExclusive(&child->input);
    DWORD written = 0;
    size_t left = count - offset;
    BOOL ok = WriteFile(child->streams[0], data + offset, left > 4096 ? 4096 : (DWORD)left, &written, NULL);
    if (!ok) child_error = GetLastError();
    ReleaseSRWLockExclusive(&child->input);
    return ok ? (int64_t)written : -1;
}

HILEN_CALL void hl_child_eof(HilenChild *child) {
    AcquireSRWLockExclusive(&child->input);
    if (child->streams[0]) CloseHandle(child->streams[0]);
    child->streams[0] = NULL;
    ReleaseSRWLockExclusive(&child->input);
}

HILEN_CALL int32_t hl_child_send(HilenChild *child, int32_t number) {
    if (number != 9 && number != 15) { child_error = ERROR_NOT_SUPPORTED; return -1; }
    if (hl_child_poll(child) >= 0 || TerminateProcess(child->process, 128 + number)) return 0;
    child_error = GetLastError();
    return -1;
}

HILEN_CALL int32_t hl_child_signal(HilenChild *child, int32_t force) {
    return hl_child_send(child, force ? 9 : 15);
}

HILEN_CALL int32_t hl_group_send(HilenChild *child, int32_t number) {
    if (!child->detached || number != 2) { child_error = ERROR_NOT_SUPPORTED; return -1; }
    if (GenerateConsoleCtrlEvent(CTRL_BREAK_EVENT, child->id)) return 0;
    child_error = GetLastError();
    return -1;
}

static bool append_string(hilen_bytes *bytes, TextView text) {
    if (text.length && memchr(text.bytes, 0, text.length)) return false;
    hilen_add_bytes(bytes, text.bytes, text.length);
    hilen_add_bytes(bytes, "", 1);
    return true;
}

HILEN_CALL Result_Captured Captured_execute(TextView program, const Array *arguments, TextView folder,
                                            const Array *variables, int32_t collect) {
    hilen_bytes name = {}, args = {}, vars = {}, paths = {}, streams[2] = {};
    bool ok = append_string(&name, program) && append_string(&paths, folder);
    for (int64_t i = 0; ok && i < arguments->count; i++)
        ok = append_string(&args, ((Text *)arguments->data)[i].view);
    for (int64_t i = 0; ok && i < variables->count; i++)
        ok = append_string(&vars, ((Text *)variables->data)[i].view);
    if (collect) hilen_add_bytes(&paths, "null\0pipe\0pipe", 15);
    else hilen_add_bytes(&paths, "inherit\0inherit\0inherit", 24);
    child_error = ERROR_INVALID_PARAMETER;
    HilenChild *child = ok ? hl_child_open(name.bytes, (uint8_t *)args.bytes, args.length,
                                            (uint8_t *)vars.bytes, vars.length, (uint8_t *)paths.bytes,
                                            paths.length, false) : NULL;
    free(name.bytes);
    free(args.bytes);
    free(vars.bytes);
    free(paths.bytes);
    bool done[2] = {!collect, !collect};
    ok = child != NULL;
    while (ok && (!done[0] || !done[1])) {
        bool progress = false;
        for (int i = 0; i < 2; i++) {
            if (done[i]) continue;
            uint8_t bytes[16384] = {};
            int64_t n = hl_child_read(child, i, bytes, sizeof bytes);
            if (n == -1) { ok = false; break; }
            if (!n) done[i] = true;
            if (n > 0) {
                hilen_add_bytes(&streams[i], (char *)bytes, n);
                progress = true;
            }
        }
        if (!progress) Sleep(1);
    }
    int code = -1;
    if (ok) {
        WaitForSingleObject(child->process, INFINITE);
        code = hl_child_poll(child);
    }
    hl_child_drop(child);
    Captured result = {};
    if (code >= 0) {
        result.code = code;
        result.output = Text_new(streams[0].bytes, streams[0].length);
        result.errors = Text_new(streams[1].bytes, streams[1].length);
    }
    free(streams[0].bytes);
    free(streams[1].bytes);
    if (code < 0) return (Result_Captured){.tag = RESULT_ERR, .as.Err = {Text_of_c(hl_child_error())}};
    return (Result_Captured){.tag = RESULT_OK, .as.Ok = {result}};
}

HILEN_CALL char *hl_filter(const char *program, const char *operation, const uint8_t *input, size_t count) {
    return NULL;
}
HILEN_CALL void hl_filter_free(char *value) {}
