#define ARCHIVE_LIMIT (64u * 1024 * 1024)
typedef struct ArchiveBuffer {
    mz_zip_archive zip;
    uint8_t *source, *bytes;
    size_t size, total;
    char *name;
} ArchiveBuffer;

ArchiveHandle hl_archive_new(void) { return hl_alloc_zero(1, sizeof(ArchiveBuffer)); }

void hl_archive_free(ArchiveHandle handle) {
    ArchiveBuffer *a = handle;
    if (a->zip.m_pState) mz_zip_end(&a->zip);
    hl_free(a->source);
    hl_free(a->bytes);
    hl_free(a->name);
    hl_free(a);
}

bool hl_zip_start(ArchiveHandle handle) {
    ArchiveBuffer *a = handle;
    return mz_zip_writer_init_heap(&a->zip, 0, 0);
}

bool hl_zip_add(ArchiveHandle handle, const char *path, const uint8_t *data, size_t count) {
    ArchiveBuffer *a = handle;
    if (count > ARCHIVE_LIMIT - a->total) return false;
    a->total += count;
    return mz_zip_writer_add_mem(&a->zip, path, data, count, 6);
}

bool hl_zip_finish(ArchiveHandle handle) {
    ArchiveBuffer *a = handle;
    void *bytes = NULL;
    if (!mz_zip_writer_finalize_heap_archive(&a->zip, &bytes, &a->size)) return false;
    a->bytes = bytes;
    return true;
}

int64_t hl_zip_open(ArchiveHandle handle, const uint8_t *data, size_t count) {
    ArchiveBuffer *a = handle;
    if (!count || !(a->source = hl_alloc(count))) return -1;
    memcpy(a->source, data, count);
    if (!mz_zip_reader_init_mem(&a->zip, a->source, count, 0)) return -1;
    return mz_zip_reader_get_num_files(&a->zip);
}

int64_t hl_zip_entry(ArchiveHandle handle, int64_t index) {
    ArchiveBuffer *a = handle;
    mz_zip_archive_file_stat stat;
    if (index < 0 || index >= mz_zip_reader_get_num_files(&a->zip) ||
        !mz_zip_reader_file_stat(&a->zip, index, &stat) || stat.m_uncomp_size > ARCHIVE_LIMIT - a->total)
        return -1;
    unsigned mode = (stat.m_external_attr >> 16) & 0170000;
    if (mode && mode != 0100000 && mode != 0040000) return -1;
    mz_uint n = mz_zip_reader_get_filename(&a->zip, index, NULL, 0);
    hl_free(a->name);
    a->name = hl_alloc(n);
    if (n < 2 || !a->name || mz_zip_reader_get_filename(&a->zip, index, a->name, n) != n ||
        strlen(a->name) != n - 1) return -1;
    if (stat.m_is_directory) {
        if (a->name[n - 2] != '/' || stat.m_uncomp_size) return -1;
        a->size = 0;
        return n - 1;
    }
    a->size = stat.m_uncomp_size;
    a->total += a->size;
    hl_free(a->bytes);
    a->bytes = hl_alloc(a->size ? a->size : 1);
    if (!a->bytes || !mz_zip_reader_extract_to_mem(&a->zip, index, a->bytes, a->size, 0)) return -1;
    return n - 1;
}

bool hl_zip_read_member(ArchiveHandle handle, const char *path) {
    ArchiveBuffer *a = handle;
    int index = mz_zip_reader_locate_file(&a->zip, path, NULL, MZ_ZIP_FLAG_CASE_SENSITIVE);
    if (index < 0 || mz_zip_reader_is_file_a_directory(&a->zip, index)) return false;
    return hl_zip_entry(handle, index) > 0;
}

int64_t hl_archive_size(ArchiveHandle handle) { return ((ArchiveBuffer *)handle)->size; }

bool hl_archive_copy(ArchiveHandle handle, bool name, uint8_t *out, size_t size) {
    ArchiveBuffer *a = handle;
    if (size != (name ? strlen(a->name) : a->size)) return false;
    if (size) memcpy(out, name ? (const void *)a->name : (const void *)a->bytes, size);
    return true;
}

static uint32_t gzip_word(const uint8_t *bytes) {
    return bytes[0] | (uint32_t)bytes[1] << 8 | (uint32_t)bytes[2] << 16 | (uint32_t)bytes[3] << 24;
}

static bool gunzip_member(ArchiveBuffer *a, const uint8_t *data, size_t count) {
    if (count < 18 || data[0] != 31 || data[1] != 139 || data[2] != 8 || (data[3] & 224)) return false;
    size_t at = 10, end = count - 8;
    if (data[3] & 4) {
        if (end < 12) return false;
        at += 2 + data[10] + 256 * data[11];
    }
    for (int flag = 8; flag <= 16; flag *= 2) {
        if (data[3] & flag) {
            while (at < end && data[at]) at++;
            if (at >= end) return false;
            at++;
        }
    }
    if (data[3] & 2) {
        if (at + 2 > end || (mz_crc32(0, data, at) & 65535) != data[at] + 256u * data[at + 1]) return false;
        at += 2;
    }
    if (at >= end) return false;
    a->size = gzip_word(data + end + 4);
    if (a->size > ARCHIVE_LIMIT) return false;
    a->bytes = hl_alloc(a->size ? a->size : 1);
    if (!a->bytes) return false;
    tinfl_decompressor decoder;
    tinfl_init(&decoder);
    size_t input = end - at, output = a->size;
    tinfl_status status = tinfl_decompress(&decoder, data + at, &input, a->bytes, a->bytes, &output,
                                           TINFL_FLAG_USING_NON_WRAPPING_OUTPUT_BUF);
    return status == TINFL_STATUS_DONE && input == end - at && output == a->size &&
           mz_crc32(0, a->bytes, output) == gzip_word(data + end);
}

bool hl_gzip(ArchiveHandle handle, const uint8_t *data, size_t count, bool decompress) {
    ArchiveBuffer *a = handle;
    if (decompress) return gunzip_member(a, data, count);
    if (count > ARCHIVE_LIMIT) return false;
    if (!count) data = (const uint8_t *)"";
    size_t n = 0;
    uint8_t *encoded = tdefl_compress_mem_to_heap(data, count, &n, tdefl_create_comp_flags_from_zip_params(6, -15, 0));
    if (!encoded) return false;
    a->size = n + 18;
    a->bytes = hl_alloc(a->size);
    if (a->bytes) {
        const uint8_t header[10] = {31, 139, 8, 0, 0, 0, 0, 0, 0, 255};
        memcpy(a->bytes, header, 10);
        memcpy(a->bytes + 10, encoded, n);
        uint32_t crc = mz_crc32(0, data, count);
        for (int i = 0; i < 4; i++) {
            a->bytes[n + 10 + i] = crc >> (8 * i);
            a->bytes[n + 14 + i] = count >> (8 * i);
        }
    }
    hl_free(encoded);
    return a->bytes != NULL;
}
