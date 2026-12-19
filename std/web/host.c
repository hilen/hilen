#include "system.h"
#include "time.h"

__attribute__((import_module("hilen"), import_name("processors"))) int32_t hilen_host_processors();
__attribute__((import_module("hilen"), import_name("zone"))) int32_t hilen_host_zone(double stamp);
__attribute__((import_module("hilen"), import_name("local_time"))) double hilen_host_local(int32_t year, int32_t month, int32_t day, int32_t hour, int32_t minute, int32_t second);

Array hilen_stack_trace() {
    return hilen_texts_new();
}

Text hilen_platform() {
    return Text_of_c("web");
}

Result_Text hilen_hostname() {
    return (Result_Text){ .tag = RESULT_ERR, .as.Err = { Text_of_c("a browser has no host name") } };
}

int64_t hilen_processors() {
    return hilen_host_processors();
}

int64_t hilen_zone(int64_t stamp) {
    return hilen_host_zone((double)stamp);
}

int64_t hilen_local(int year, int month, int day, int hour, int minute, int second) {
    return (int64_t)hilen_host_local(year, month, day, hour, minute, second);
}
