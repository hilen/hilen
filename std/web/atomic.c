#include <pthread.h>
#include <stdint.h>
#include <string.h>

// clang calls these for an atomic value above 8 bytes. It refuses a
// definition under the real name, so each one gets it as a label.
typedef unsigned __int128 Wide;

static pthread_mutex_t locks[64] = {};

static pthread_mutex_t *enter(const void *cell) {
    pthread_mutex_t *lock = &locks[((uintptr_t)cell >> 4) % 64];
    pthread_mutex_lock(lock);
    return lock;
}

void hilen_load(size_t size, const void *cell, void *into, int order) __asm__("__atomic_load");
void hilen_load(size_t size, const void *cell, void *into, int order) {
    pthread_mutex_t *lock = enter(cell);
    memcpy(into, cell, size);
    pthread_mutex_unlock(lock);
}

void hilen_store(size_t size, void *cell, const void *value, int order) __asm__("__atomic_store");
void hilen_store(size_t size, void *cell, const void *value, int order) {
    pthread_mutex_t *lock = enter(cell);
    memcpy(cell, value, size);
    pthread_mutex_unlock(lock);
}

void hilen_exchange(size_t size, void *cell, const void *value, void *old, int order) __asm__("__atomic_exchange");
void hilen_exchange(size_t size, void *cell, const void *value, void *old, int order) {
    pthread_mutex_t *lock = enter(cell);
    memcpy(old, cell, size);
    memcpy(cell, value, size);
    pthread_mutex_unlock(lock);
}

bool hilen_compare(size_t size, void *cell, void *expected, const void *value, int success, int failure) __asm__("__atomic_compare_exchange");
bool hilen_compare(size_t size, void *cell, void *expected, const void *value, int success, int failure) {
    pthread_mutex_t *lock = enter(cell);
    bool same = memcmp(cell, expected, size) == 0;
    if (same) {
        memcpy(cell, value, size);
    } else {
        memcpy(expected, cell, size);
    }
    pthread_mutex_unlock(lock);
    return same;
}

Wide hilen_load_wide(const void *cell, int order) __asm__("__atomic_load_16");
Wide hilen_load_wide(const void *cell, int order) {
    Wide value = 0;
    hilen_load(sizeof value, cell, &value, order);
    return value;
}

void hilen_store_wide(void *cell, Wide value, int order) __asm__("__atomic_store_16");
void hilen_store_wide(void *cell, Wide value, int order) {
    hilen_store(sizeof value, cell, &value, order);
}

Wide hilen_exchange_wide(void *cell, Wide value, int order) __asm__("__atomic_exchange_16");
Wide hilen_exchange_wide(void *cell, Wide value, int order) {
    Wide old = 0;
    hilen_exchange(sizeof value, cell, &value, &old, order);
    return old;
}

bool hilen_compare_wide(void *cell, void *expected, Wide value, int success, int failure) __asm__("__atomic_compare_exchange_16");
bool hilen_compare_wide(void *cell, void *expected, Wide value, int success, int failure) {
    return hilen_compare(sizeof value, cell, expected, &value, success, failure);
}

Wide hilen_fetch_add_wide(void *cell, Wide amount, int order) __asm__("__atomic_fetch_add_16");
Wide hilen_fetch_add_wide(void *cell, Wide amount, int order) {
    pthread_mutex_t *lock = enter(cell);
    Wide old = 0;
    memcpy(&old, cell, sizeof old);
    Wide sum = old + amount;
    memcpy(cell, &sum, sizeof sum);
    pthread_mutex_unlock(lock);
    return old;
}
