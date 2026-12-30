#include <stdbool.h>
#ifdef __APPLE__
#include <TargetConditionals.h>
#endif
#if defined(__APPLE__) && TARGET_OS_OSX
#define FileInfo AppleFileInfo
#include <ApplicationServices/ApplicationServices.h>
#undef FileInfo
#endif

static bool parser_sdk_is_present(void) {
#if defined(__APPLE__) && TARGET_OS_OSX
    return sizeof(struct Pattern) > 0;
#else
    return true;
#endif
}
