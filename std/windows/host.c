#define _WIN32_WINNT 0x0A00
#include <windows.h>
#include <stdio.h>
#include <time.h>
#include "system.h"
#include "time.h"

HILEN_CALL Array hilen_stack_trace(void) {
    void *frames[64] = {};
    // Unwind the native runtime before following the portable frame pointers.
    ULONG_PTR low, high;
    GetCurrentThreadStackLimits(&low, &high);
    CONTEXT context = {};
    RtlCaptureContext(&context);
#ifdef __aarch64__
    DWORD64 pc = context.Pc;
#else
    DWORD64 pc = context.Rip;
#endif
    DWORD64 image, frame_base;
    void *handler = nullptr;
    PRUNTIME_FUNCTION entry = RtlLookupFunctionEntry(pc, &image, NULL);
    if (entry) RtlVirtualUnwind(UNW_FLAG_NHANDLER, image, pc, entry, &context, &handler, &frame_base, NULL);
#ifdef __aarch64__
    uintptr_t current = context.Fp;
#else
    uintptr_t current = context.Rbp;
#endif
    unsigned count = 1;
    frames[0] = __builtin_return_address(0);
    if (!entry) current = 0;
    while (count < 64 && current >= low && current <= high - 2 * sizeof(void *) &&
           current % sizeof(void *) == 0) {
        void **frame = (void **)current;
        if (!frame[1]) break;
        frames[count++] = frame[1];
        uintptr_t next = (uintptr_t)frame[0];
        if (next <= current) break;
        current = next;
    }
    Array result = hilen_texts_new();
    while (count) {
        char label[32] = {};
        int n = snprintf(label, sizeof label, "%p", frames[--count]);
        hilen_texts_add(&result, label, n);
    }
    return result;
}

HILEN_CALL Text hilen_platform(void) { return Text_of_c("windows"); }

HILEN_CALL Result_Text hilen_hostname(void) {
    char name[MAX_COMPUTERNAME_LENGTH + 1] = {};
    DWORD size = sizeof name;
    if (!GetComputerNameA(name, &size))
        return (Result_Text){.tag = RESULT_ERR, .as.Err = {Text_of_c("cannot read computer name")}};
    return (Result_Text){.tag = RESULT_OK, .as.Ok = {Text_new(name, size)}};
}

HILEN_CALL int64_t hilen_processors(void) { return GetActiveProcessorCount(ALL_PROCESSOR_GROUPS); }

HILEN_CALL int64_t hilen_zone(int64_t stamp) {
    time_t seconds = stamp / 1000;
    struct tm parts = {};
    if (localtime_s(&parts, &seconds)) return 0;
    return _mkgmtime(&parts) - seconds;
}

HILEN_CALL int64_t hilen_local(int year, int month, int day, int hour, int minute, int second) {
    struct tm parts = {.tm_year = year, .tm_mon = month, .tm_mday = day, .tm_hour = hour,
                       .tm_min = minute, .tm_sec = second, .tm_isdst = -1};
    return mktime(&parts) * 1000;
}
