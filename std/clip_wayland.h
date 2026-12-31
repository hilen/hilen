#ifndef HILEN_CLIP_WAYLAND_H
#define HILEN_CLIP_WAYLAND_H
#include <fcntl.h>
#include <signal.h>
#include <stdio.h>
#include <sys/socket.h>
#include <sys/un.h>
#include <unistd.h>

typedef enum ClipObject {
    CLIP_DISPLAY = 1, CLIP_REGISTRY, CLIP_DISCOVERED, CLIP_SEAT, CLIP_MANAGER,
    CLIP_DEVICE, CLIP_SOURCE, CLIP_READY
} ClipObject;

typedef struct ClipWayland {
    int socket;
    int descriptors[32];
    size_t pending;
    uint32_t seat, manager, selection, offer, primary;
    const char *protocol, *mime, *alternate, *match, *selected;
    ClipboardData payload;
} ClipWayland;

static int clip_socket(const char *display) {
    struct sockaddr_un address = { .sun_family = AF_UNIX };
    const char *root = getenv("XDG_RUNTIME_DIR");
    if (*display != '/' && !root) return -1;
    int n = *display == '/' ? snprintf(address.sun_path, sizeof(address.sun_path), "%s", display)
        : snprintf(address.sun_path, sizeof(address.sun_path), "%s/%s", root, display);
    if (n < 0 || (size_t)n >= sizeof(address.sun_path)) return -1;
    int fd = socket(AF_UNIX, SOCK_STREAM | SOCK_CLOEXEC, 0);
    if (fd >= 0 && connect(fd, (struct sockaddr *)&address, sizeof(address))) {
        close(fd);
        return -1;
    }
    return fd;
}

static bool clip_request(ClipWayland *w, uint32_t id, unsigned opcode, uint32_t arg,
                         const char *name, uint32_t bind, int fd) {
    uint32_t words[48] = {id};
    size_t count = 2;
    if (arg) words[count++] = arg;
    if (name) {
        size_t length = strlen(name) + 1;
        if (length > 128) return false;
        words[count++] = length;
        memcpy(words + count, name, length);
        count += (length + 3) / 4;
    }
    if (bind) {
        words[count++] = 1;
        words[count++] = bind;
    }
    words[1] = (count * 4 << 16) | opcode;
    struct iovec vec = {words, count * 4};
    struct msghdr message = {.msg_iov = &vec, .msg_iovlen = 1};
    unsigned char control[CMSG_SPACE(sizeof(int))] = {0};
    if (fd >= 0) {
        message.msg_control = control;
        message.msg_controllen = sizeof(control);
        struct cmsghdr *header = CMSG_FIRSTHDR(&message);
        header->cmsg_level = SOL_SOCKET;
        header->cmsg_type = SCM_RIGHTS;
        header->cmsg_len = CMSG_LEN(sizeof(int));
        memcpy(CMSG_DATA(header), &fd, sizeof(fd));
    }
    return sendmsg(w->socket, &message, MSG_NOSIGNAL) == (ssize_t)vec.iov_len;
}

static bool clip_pipe(int fd, bool sending, ClipboardData *data) {
    struct pollfd poller = {fd, sending ? POLLOUT : POLLIN, 0};
    if (fcntl(fd, F_SETFL, O_NONBLOCK) < 0) return false;
    size_t at = 0;
    for (;;) {
        uint8_t bytes[16384];
        if (sending && at == data->size) return true;
        ssize_t n = sending ? write(fd, data->bytes + at, data->size - at) : read(fd, bytes, sizeof(bytes));
        if (n < 0 && errno == EINTR) continue;
        if (n < 0 && errno == EAGAIN) {
            if (clip_wait(&poller, 3000)) continue;
            return !sending && (poller.revents & POLLHUP);
        }
        if (n <= 0) return !sending && n == 0;
        if (!sending && !clip_append(data, bytes, n)) return false;
        at += n;
    }
}

static const char *clip_name(const uint32_t *words, size_t count) {
    if (!count || !words[0] || words[0] > (count - 1) * 4) return NULL;
    const char *name = (const char *)(words + 1);
    return name[words[0] - 1] ? NULL : name;
}

static bool clip_wayland_event(ClipWayland *w, uint32_t until, uint32_t id, uint16_t opcode,
                               uint32_t *args, size_t count, int fd) {
    if (id == CLIP_DISPLAY) return opcode != 0;
    if (id == CLIP_REGISTRY && opcode == 0 && count >= 3) {
        const char *name = clip_name(args + 1, count - 1);
        if (!name) return false;
        if (!w->seat && !strcmp(name, "wl_seat")) w->seat = args[0];
        if (!strcmp(name, "ext_data_control_manager_v1")) {
            w->manager = args[0];
            w->protocol = "ext_data_control_manager_v1";
        } else if (!w->manager && !strcmp(name, "zwlr_data_control_manager_v1")) {
            w->manager = args[0];
            w->protocol = "zwlr_data_control_manager_v1";
        }
    } else if (id == CLIP_DEVICE) {
        if (opcode == 2 || !count) return false;
        if (opcode == 0) {
            w->offer = args[0];
            w->match = NULL;
        } else if (opcode == 1 || opcode == 3) {
            uint32_t *slot = opcode == 1 ? &w->selection : &w->primary;
            if (*slot && !clip_request(w, *slot, 1, 0, NULL, 0, -1)) return false;
            *slot = args[0];
            if (opcode == 1) w->selected = w->selection == w->offer ? w->match : NULL;
        }
    } else if (id == w->offer && !opcode && until) {
        const char *name = clip_name(args, count);
        if (name && !strcmp(name, w->mime)) w->match = w->mime;
        else if (name && w->alternate && !strcmp(name, w->alternate) && !w->match) w->match = w->alternate;
    } else if (id == CLIP_SOURCE) {
        if (opcode != 0 || fd < 0) return false;
        const char *name = clip_name(args, count);
        if (name && (!strcmp(name, w->mime) || (w->alternate && !strcmp(name, w->alternate))))
            clip_pipe(fd, true, &w->payload);
    }
    return true;
}

static bool clip_dispatch(ClipWayland *w, uint32_t until) {
    struct pollfd socket = {w->socket, POLLIN, 0};
    for (;;) {
        if (!clip_wait(&socket, until ? 3000 : -1)) return false;
        uint32_t words[16384];
        size_t size = 8, received = 0;
        while (received < size) {
            unsigned char control[CMSG_SPACE(sizeof(w->descriptors))] = {0};
            struct iovec vec = {(uint8_t *)words + received, size - received};
            struct msghdr message = {.msg_iov = &vec, .msg_iovlen = 1,
                                     .msg_control = control, .msg_controllen = sizeof(control)};
            ssize_t n = recvmsg(w->socket, &message, MSG_CMSG_CLOEXEC);
            if (n < 0 && errno == EINTR) continue;
            if (n <= 0) return false;
            // Wayland sends descriptors in order, sometimes before their events.
            for (struct cmsghdr *h = CMSG_FIRSTHDR(&message); h; h = CMSG_NXTHDR(&message, h)) {
                if (h->cmsg_level != SOL_SOCKET || h->cmsg_type != SCM_RIGHTS) continue;
                size_t count = (h->cmsg_len - CMSG_LEN(0)) / sizeof(int);
                int *fds = (int *)CMSG_DATA(h);
                if (w->pending + count > sizeof(w->descriptors) / sizeof(int)) {
                    for (size_t i = 0; i < count; i++) close(fds[i]);
                    return false;
                }
                memcpy(w->descriptors + w->pending, fds, count * sizeof(int));
                w->pending += count;
            }
            if (message.msg_flags & MSG_CTRUNC) return false;
            received += n;
            if (received == 8) {
                size = words[1] >> 16;
                if (size < 8 || size % 4) return false;
            }
            if (received < size && !clip_wait(&socket, 3000)) return false;
        }
        int fd = -1;
        if (words[0] == CLIP_SOURCE && words[0] != until && !(words[1] & 65535) && w->pending) {
            fd = w->descriptors[0];
            w->pending--;
            memmove(w->descriptors, w->descriptors + 1, w->pending * sizeof(int));
        }
        bool ok = words[0] == until || clip_wayland_event(w, until, words[0], words[1] & 65535,
                                                         words + 2, size / 4 - 2, fd);
        if (fd >= 0) close(fd);
        if (!ok || words[0] == until) return ok;
    }
}

static void clip_wayland_close(ClipWayland *w) {
    for (size_t i = 0; i < w->pending; i++) close(w->descriptors[i]);
    if (w->socket >= 0) close(w->socket);
    free(w->payload.bytes);
    free(w);
}

static void *clip_wayland_owner(void *context) {
    ClipWayland *w = context;
    sigset_t signals;
    sigemptyset(&signals);
    sigaddset(&signals, SIGPIPE);
    pthread_sigmask(SIG_BLOCK, &signals, NULL);
    clip_dispatch(w, 0);
    clip_wayland_close(w);
    return NULL;
}

static bool clip_wayland_transfer(const char *display, int kind, const char *mime, bool sending, ClipboardData *data) {
    ClipWayland *w = calloc(1, sizeof(*w));
    if (!w) return false;
    w->mime = mime;
    w->alternate = kind == CLIP_TEXT ? "text/plain" : NULL;
    w->socket = clip_socket(display);
    bool ok = false;
    if (w->socket < 0 || !clip_request(w, CLIP_DISPLAY, 1, CLIP_REGISTRY, NULL, 0, -1) ||
        !clip_request(w, CLIP_DISPLAY, 0, CLIP_DISCOVERED, NULL, 0, -1) ||
        !clip_dispatch(w, CLIP_DISCOVERED) || !w->manager || !w->seat ||
        !clip_request(w, CLIP_REGISTRY, 0, w->seat, "wl_seat", CLIP_SEAT, -1) ||
        !clip_request(w, CLIP_REGISTRY, 0, w->manager, w->protocol, CLIP_MANAGER, -1)) goto done;
    uint32_t device[] = {CLIP_MANAGER, (16 << 16) | 1, CLIP_DEVICE, CLIP_SEAT};
    if (send(w->socket, device, sizeof(device), MSG_NOSIGNAL) != sizeof(device)) goto done;
    if (sending && (!clip_append(&w->payload, data->bytes, data->size) ||
        !clip_request(w, CLIP_MANAGER, 0, CLIP_SOURCE, NULL, 0, -1) ||
        !clip_request(w, CLIP_SOURCE, 0, 0, mime, 0, -1) ||
        (w->alternate && !clip_request(w, CLIP_SOURCE, 0, 0, w->alternate, 0, -1)) ||
        !clip_request(w, CLIP_DEVICE, 0, CLIP_SOURCE, NULL, 0, -1))) goto done;
    uint32_t ready = sending ? CLIP_READY : CLIP_SOURCE;
    if (!clip_request(w, CLIP_DISPLAY, 0, ready, NULL, 0, -1) || !clip_dispatch(w, ready)) goto done;
    if (sending) {
        if (clip_start(clip_wayland_owner, w)) return true;
    } else if (w->selected && w->selection) {
        int fds[2];
        if (pipe2(fds, O_CLOEXEC)) goto done;
        bool requested = clip_request(w, w->selection, 0, 0, w->selected, 0, fds[1]);
        close(fds[1]);
        ok = requested && clip_pipe(fds[0], false, data);
        close(fds[0]);
    }
done:
    clip_wayland_close(w);
    return ok;
}
#endif
