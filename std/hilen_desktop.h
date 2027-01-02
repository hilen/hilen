#pragma once
#include "abi.h"
#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

struct HkKey;
struct ShotPixels;
struct ShotList;

HILEN_CALL bool hk_valid(const char *s);
HILEN_CALL const char* hk_error(void);
HILEN_CALL struct HkKey* hk_open(const char *name, int32_t flags);
HILEN_CALL void hk_keep(struct HkKey *key);
HILEN_CALL bool hk_close(struct HkKey *key);
HILEN_CALL void hk_drop(struct HkKey *key);
HILEN_CALL int32_t hk_poll(struct HkKey *key);

HILEN_CALL const char* shot_error(void);
HILEN_CALL void shot_free_list(struct ShotList *l);
HILEN_CALL void shot_free(struct ShotPixels *p);
HILEN_CALL int64_t shot_count(struct ShotList *l);
HILEN_CALL int64_t shot_attr(struct ShotList *l,int64_t i,int32_t field);
HILEN_CALL double shot_scale(struct ShotList *l,int64_t i);
HILEN_CALL int64_t shot_width(struct ShotPixels *p);
HILEN_CALL int64_t shot_height(struct ShotPixels *p);
HILEN_CALL double shot_wide(struct ShotPixels *p);
HILEN_CALL double shot_high(struct ShotPixels *p);
HILEN_CALL const uint8_t* shot_bytes(struct ShotPixels *p,size_t *count);
HILEN_CALL bool shot_access(bool ask);
HILEN_CALL struct ShotPixels* shot_take(int64_t target,bool window);
HILEN_CALL struct ShotList* shot_list(void);

struct StoredValue;
HILEN_CALL void stored_free(struct StoredValue *value);
HILEN_CALL const unsigned char* stored_bytes(struct StoredValue *value, size_t *count);
HILEN_CALL bool stored_found(struct StoredValue *value);
HILEN_CALL struct StoredValue* system_secret(const char *slot, int32_t op, const char *value);
HILEN_CALL bool hl_private_write(const char *path, const uint8_t *bytes, size_t size);
HILEN_CALL const char* hl_legacy_device_id(void);

struct HilenPost;
HILEN_CALL struct HilenPost* hl_https_post(const char *url, const char *headers, const uint8_t *body, size_t count);
HILEN_CALL int32_t hl_post_status(struct HilenPost *request);
HILEN_CALL const uint8_t* hl_post_body(struct HilenPost *request, size_t *count);
HILEN_CALL void hl_post_drop(struct HilenPost *request);
HILEN_CALL bool hl_system_log(int32_t level, const char *message);
