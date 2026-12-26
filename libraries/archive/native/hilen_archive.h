#ifndef HILEN_ARCHIVE_H
#define HILEN_ARCHIVE_H
#include <stddef.h>
#include <stdint.h>
typedef void *ArchiveHandle;
ArchiveHandle hl_archive_new(void);
void hl_archive_free(ArchiveHandle handle);
bool hl_zip_start(ArchiveHandle handle);
bool hl_zip_add(ArchiveHandle handle, const char *path, const uint8_t *data, size_t count);
bool hl_zip_finish(ArchiveHandle handle);
int64_t hl_zip_open(ArchiveHandle handle, const uint8_t *data, size_t count);
int64_t hl_zip_entry(ArchiveHandle handle, int64_t index);
bool hl_zip_read_member(ArchiveHandle handle, const char *path);
bool hl_archive_copy(ArchiveHandle handle, bool name, uint8_t *out, size_t size);
int64_t hl_archive_size(ArchiveHandle handle);
bool hl_gzip(ArchiveHandle handle, const uint8_t *data, size_t count, bool decompress);
#endif
