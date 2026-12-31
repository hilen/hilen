#ifndef HILEN_CLIP_X11_H
#define HILEN_CLIP_X11_H
#include <stdio.h>
#include <sys/socket.h>
#include <sys/un.h>
#include <unistd.h>

typedef enum ClipXOpcode {
    X_CREATE = 1, X_INTERN = 16, X_CHANGE = 18, X_GET = 20, X_SET_OWNER = 22,
    X_GET_OWNER = 23, X_CONVERT = 24, X_SEND = 25
} ClipXOpcode;

typedef enum ClipXEvent {
    X_REPLY = 1, X_PROPERTY = 28, X_CLEAR = 29, X_REQUEST = 30, X_NOTIFY = 31
} ClipXEvent;

typedef struct ClipX {
    int fd;
    uint32_t window, selection, targets, format, alternate, incr, chunk;
    ClipboardData data;
} ClipX;

static bool clip_x_send(ClipX *x, const void *bytes, size_t count) {
    const uint8_t *p = bytes;
    while (count) {
        ssize_t n = send(x->fd, p, count, MSG_NOSIGNAL);
        if (n < 0 && errno == EINTR) continue;
        if (n <= 0) return false;
        p += n;
        count -= n;
    }
    return true;
}

static bool clip_x_read(ClipX *x, void *bytes, size_t count) {
    uint8_t *p = bytes;
    struct pollfd fd = {x->fd, POLLIN, 0};
    while (count) {
        if (!clip_wait(&fd, 3000)) return false;
        ssize_t n = recv(x->fd, p, count, 0);
        if (n < 0 && errno == EINTR) continue;
        if (n <= 0) return false;
        p += n;
        count -= n;
    }
    return true;
}

static bool clip_x_reply(ClipX *x, uint32_t reply[8]) {
    while (clip_x_read(x, reply, 32)) {
        if ((reply[0] & 255) == X_REPLY) return true;
        if ((reply[0] & 127) != X_PROPERTY) break;
    }
    return false;
}

static int clip_x_length(FILE *file) {
    int high = getc(file), low = getc(file);
    return high < 0 || low < 0 ? -1 : high * 256 + low;
}

static bool clip_x_field(FILE *file, const char *value, bool *match) {
    int size = clip_x_length(file);
    if (size < 0) return false;
    if (!value || (size_t)size != strlen(value)) *match = false;
    for (int i = 0; i < size; i++) {
        int c = getc(file);
        if (c < 0) return false;
        if (*match && c != (unsigned char)value[i]) *match = false;
    }
    return true;
}

static bool clip_x_cookie(const char *number, unsigned char cookie[16]) {
    const char *path = getenv("XAUTHORITY");
    char fallback[4096], host[256];
    if (!path || !*path) {
        const char *home = getenv("HOME");
        if (!home || snprintf(fallback, sizeof fallback, "%s/.Xauthority", home) >= (int)sizeof fallback) return false;
        path = fallback;
    }
    if (gethostname(host, sizeof host)) return false;
    FILE *file = fopen(path, "rbe");
    if (!file) return false;
    bool found = false;
    for (;;) {
        int family = clip_x_length(file);
        if (family < 0) break;
        bool local = family == 256;
        if (!clip_x_field(file, host, &local)) break;
        bool match = local || family == 65535;
        if (!clip_x_field(file, number, &match) || !clip_x_field(file, "MIT-MAGIC-COOKIE-1", &match)) break;
        int n = clip_x_length(file);
        if (match && n == 16) {
            found = fread(cookie, 1, 16, file) == 16;
            break;
        }
        if (n < 0 || fseek(file, n, SEEK_CUR)) break;
    }
    fclose(file);
    return found;
}

static uint32_t clip_atom(ClipX *x, const char *name) {
    size_t size = strlen(name), words = 2 + (size + 3) / 4;
    if (words > 16) return 0;
    uint32_t request[16] = {X_INTERN | (words << 16), size}, reply[8];
    memcpy(request + 2, name, size);
    if (!clip_x_send(x, request, words * 4) || !clip_x_reply(x, reply)) return 0;
    return reply[2];
}

static bool clip_x_open(ClipX *x, int kind, const char *mime) {
    const char *display = getenv("DISPLAY");
    if (!display) return false;
    if (!strncmp(display, "unix", 4)) display += 4;
    if (*display++ != ':') return false;
    size_t digits = strspn(display, "0123456789");
    if (!digits || digits > 10 || (display[digits] && display[digits] != '.')) return false;
    char number[11] = {0};
    memcpy(number, display, digits);
    struct sockaddr_un address = {.sun_family = AF_UNIX};
    snprintf(address.sun_path, sizeof address.sun_path, "/tmp/.X11-unix/X%s", number);
    x->fd = socket(AF_UNIX, SOCK_STREAM | SOCK_CLOEXEC, 0);
    if (x->fd < 0 || connect(x->fd, (struct sockaddr *)&address, sizeof address)) return false;

    uint16_t setup[6] = {'l', 11};
    unsigned char auth[36] = "MIT-MAGIC-COOKIE-1";
    if (clip_x_cookie(number, auth + 20)) {
        setup[3] = 18;
        setup[4] = 16;
    }
    uint16_t prefix[4];
    if (!clip_x_send(x, setup, sizeof setup) || (setup[3] && !clip_x_send(x, auth, sizeof auth)) ||
        !clip_x_read(x, prefix, sizeof prefix) || (prefix[0] & 255) != 1 || prefix[3] < 9) return false;
    uint32_t *info = malloc(prefix[3] * 4);
    if (!info) return false;
    bool read = clip_x_read(x, info, prefix[3] * 4);
    uint32_t root = 0;
    if (read) {
        size_t first = 8 + ((info[4] & 65535) + 3) / 4 + 2 * ((info[5] >> 8) & 255);
        if (first < prefix[3] && (info[5] & 255)) root = info[first];
        x->window = info[1];
        x->chunk = (info[4] >> 16) * 4;
    }
    free(info);
    if (!root || !x->window || x->chunk <= 24) return false;
    x->chunk -= 24;
    uint32_t create[] = {X_CREATE | (9 << 16), x->window, root, 0, 0x10001,
                         1 << 16, 0, 1 << 11, 1 << 22};
    if (!clip_x_send(x, create, sizeof create)) return false;
    x->selection = clip_atom(x, "CLIPBOARD");
    x->targets = clip_atom(x, "TARGETS");
    x->incr = clip_atom(x, "INCR");
    x->format = clip_atom(x, kind == CLIP_TEXT ? "UTF8_STRING" : mime);
    x->alternate = kind == CLIP_TEXT ? clip_atom(x, mime) : x->format;
    return x->selection && x->targets && x->incr && x->format && x->alternate;
}

static void clip_x_close(ClipX *x) {
    if (x->fd >= 0) close(x->fd);
    free(x->data.bytes);
    free(x);
}

static bool clip_x_serve(ClipX *x, const uint32_t event[8]) {
    uint32_t client = event[3], target = event[5], key = event[6] ? event[6] : target;
    uint32_t reply[11] = {X_SEND | (11 << 16), client, 0, X_NOTIFY, event[1], client, x->selection, target};
    if (target == x->targets) {
        uint32_t count = x->format == x->alternate ? 2 : 3;
        uint32_t types[] = {X_CHANGE | ((6 + count) << 16), client, key, 4, 32, count,
                            x->targets, x->format, x->alternate};
        if (!clip_x_send(x, types, (6 + count) * 4)) return false;
        reply[8] = key;
    } else if (target == x->format || target == x->alternate) {
        size_t at = 0;
        do {
            size_t count = x->data.size - at;
            if (count > x->chunk) count = x->chunk;
            uint32_t words = 6 + (count + 3) / 4;
            uint32_t change[] = {X_CHANGE | (at ? 2 << 8 : 0) | (words << 16), client, key, target, 8, count};
            if (!clip_x_send(x, change, sizeof change) ||
                (count && !clip_x_send(x, x->data.bytes + at, count)) ||
                !clip_x_send(x, "\0\0\0", (4 - count % 4) % 4)) return false;
            at += count;
        } while (at < x->data.size);
        reply[8] = key;
    }
    return clip_x_send(x, reply, sizeof reply);
}

static void *clip_x_owner(void *state) {
    ClipX *x = state;
    struct pollfd fd = {x->fd, POLLIN, 0};
    uint32_t event[8];
    while (clip_wait(&fd, -1) && clip_x_read(x, event, sizeof event)) {
        int type = event[0] & 255;
        if (type == X_CLEAR || (type == X_REQUEST && !clip_x_serve(x, event))) break;
    }
    clip_x_close(x);
    return NULL;
}

static bool clip_x_receive(ClipX *x, ClipboardData *data) {
    uint32_t convert[] = {X_CONVERT | (6 << 16), x->window, x->selection, x->format, x->selection, 0};
    uint32_t get[] = {X_GET | (1 << 8) | (6 << 16), x->window, x->selection, 0, 0, 0x1fffffff};
    uint32_t event[8], reply[8];
    bool incremental = false;
    if (!clip_x_send(x, convert, sizeof convert)) return false;
    while (clip_x_read(x, event, sizeof event)) {
        int type = event[0] & 127;
        if (!type) return false;
        if (incremental) {
            if (type != X_PROPERTY || event[2] != x->selection || (event[4] & 255)) continue;
        } else {
            if (type != X_NOTIFY || event[2] != x->window || event[3] != x->selection) continue;
            if (!event[5] && convert[3] != x->alternate) {
                convert[3] = x->alternate;
                if (!clip_x_send(x, convert, sizeof convert)) return false;
                continue;
            }
            if (event[5] != x->selection) return false;
        }
        if (!clip_x_send(x, get, sizeof get) || !clip_x_reply(x, reply)) return false;
        if (!incremental && reply[2] == x->incr) {
            uint32_t announced;
            if (reply[1] != 1 || !clip_x_read(x, &announced, 4)) return false;
            incremental = true;
            continue;
        }
        size_t count = reply[4];
        if ((reply[0] >> 8 & 255) != 8 || reply[3] || reply[1] != (count + 3) / 4) return false;
        uint8_t block[16384];
        for (size_t at = 0; at < count;) {
            size_t n = count - at;
            if (n > sizeof block) n = sizeof block;
            if (!clip_x_read(x, block, (n + 3) & ~(size_t)3) || !clip_append(data, block, n)) return false;
            at += n;
        }
        if (!incremental || !count) return true;
    }
    return false;
}

static bool clip_x_transfer(int kind, const char *mime, bool sending, ClipboardData *data) {
    ClipX *x = calloc(1, sizeof(*x));
    if (!x) return false;
    x->fd = -1;
    bool ok = false;
    if (clip_x_open(x, kind, mime)) {
        if (!sending) ok = clip_x_receive(x, data);
        else if (clip_append(&x->data, data->bytes, data->size)) {
            uint32_t own[] = {X_SET_OWNER | (4 << 16), x->window, x->selection, 0,
                              X_GET_OWNER | (2 << 16), x->selection};
            uint32_t reply[8];
            if (clip_x_send(x, own, sizeof own) && clip_x_reply(x, reply) && reply[2] == x->window &&
                clip_start(clip_x_owner, x)) return true;
        }
    }
    clip_x_close(x);
    return ok;
}
#endif
