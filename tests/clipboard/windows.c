#include "../../std/clipboard.c"
#include <assert.h>
#include <stdio.h>

static void roundtrip(int kind, const char *bytes, size_t size) {
    ClipboardData result = {0};
    HGLOBAL storage = clip_pack(kind, (const uint8_t *)bytes, size);
    assert(storage && clip_extract(kind, storage, &result));
    assert(result.size == size && !memcmp(result.bytes, bytes, size));
    GlobalFree(storage);
    free(result.bytes);
}

static void exchange(int kind, const char *bytes, size_t size) {
    assert(hl_clip_write(kind, (const uint8_t *)bytes, size));
    ClipboardData *result = hl_clip_read(kind);
    assert(result && result->size == size && !memcmp(result->bytes, bytes, size));
    hl_clip_free(result);
}

int main(int argc, char **argv) {
    const char paths[] = "C:\\a b#1%\0D:\\日本語.png";
    roundtrip(CLIP_TEXT, "Žąsis 🙂", strlen("Žąsis 🙂"));
    roundtrip(CLIP_FILES, paths, sizeof(paths));
    const char png[] = {137,80,78,71,13,10,26,10,0,0,0,13,73,72,68,82,0,0,0,1,0,0,0,1,
        8,4,0,0,0,181,28,12,2,0,0,0,11,73,68,65,84,120,218,99,100,248,15,0,1,5,1,1,
        39,24,227,102,0,0,0,0,73,69,78,68,174,66,96,130};
    roundtrip(CLIP_PNG, png, sizeof(png));

    if (argc != 2 || strcmp(argv[1], "--private")) return 0;
    // A private window station has its own clipboard.
    WCHAR name[64];
    wsprintfW(name, L"HilenTest%lu", GetCurrentProcessId());
    HWINSTA station = CreateWindowStationW(name, 0, WINSTA_ACCESSCLIPBOARD | WINSTA_CREATEDESKTOP | WINSTA_ACCESSGLOBALATOMS | WINSTA_READATTRIBUTES, NULL);
    if (!station || GetLastError() == ERROR_ALREADY_EXISTS || !SetProcessWindowStation(station)) {
        fprintf(stderr, "private window station unavailable: %lu\n", GetLastError());
        return 77;
    }
    HDESK desktop = CreateDesktopW(L"ClipboardTest", NULL, NULL, 0, DESKTOP_CREATEWINDOW | DESKTOP_READOBJECTS | DESKTOP_WRITEOBJECTS, NULL);
    if (!desktop || !SetThreadDesktop(desktop)) {
        fprintf(stderr, "private desktop unavailable: %lu\n", GetLastError());
        return 77;
    }
    exchange(CLIP_TEXT, "Žąsis 🙂", strlen("Žąsis 🙂"));
    exchange(CLIP_FILES, paths, sizeof(paths));
    exchange(CLIP_PNG, png, sizeof(png));
}
