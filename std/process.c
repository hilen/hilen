#define _GNU_SOURCE
#define _DARWIN_C_SOURCE

#include <errno.h>
#include <fcntl.h>
#include <poll.h>
#include <pthread.h>
#include <signal.h>
#include <spawn.h>
#include <sys/socket.h>
#include <sys/types.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/wait.h>
#include <unistd.h>

#include "memory.h"
#include "process.h"

// macOS 26 deprecates the _np name, older systems and glibc have only that one.
static int hilen_add_chdir(posix_spawn_file_actions_t *actions, const char *folder) {
#if defined(__ENVIRONMENT_MAC_OS_X_VERSION_MIN_REQUIRED__) && __ENVIRONMENT_MAC_OS_X_VERSION_MIN_REQUIRED__ >= 260000
    return posix_spawn_file_actions_addchdir(actions, folder);
#else
    return posix_spawn_file_actions_addchdir_np(actions, folder);
#endif
}

typedef struct HilenChild {
    _Atomic size_t refs;
    pthread_mutex_t lock;
    pid_t pid, original;
    bool detached;
    int input;
    int output;
    int errors;
    int code;
} HilenChild;

extern char **environ;

/* A spawn must not see a pipe between creation and FD_CLOEXEC. */
static pthread_mutex_t spawn_lock = PTHREAD_MUTEX_INITIALIZER;

typedef struct Launch {
    char **arguments;
    char **environment;
    char *folder;
    const char *path;
    size_t inherited;
} Launch;

static char *hilen_process_string(TextView text) {
    if (memchr(text.bytes, 0, (size_t)text.length) != nullptr) {
        return nullptr;
    }
    char *copy = strndup(text.bytes, (size_t)text.length);
    if (copy == nullptr) {
        hilen_stop("out of memory");
    }
    return copy;
}

static void hilen_release_launch(Launch launch) {
    for (size_t i = 0; launch.arguments[i] != nullptr; i++) {
        free(launch.arguments[i]);
    }
    for (size_t i = launch.inherited; launch.environment[i] != nullptr; i++) {
        free(launch.environment[i]);
    }
    free(launch.environment);
    free(launch.arguments);
    free(launch.folder);
}

static int hilen_prepare_launch(Launch *launch, TextView program, const Array *arguments,
                               TextView folder, const Array *variables) {
    size_t count = 0;
    while (environ[count] != nullptr) {
        count++;
    }
    launch->arguments = calloc((size_t)arguments->count + 2, sizeof(char *));
    launch->environment = calloc(count + (size_t)variables->count + 1, sizeof(char *));
    if (launch->arguments == nullptr || launch->environment == nullptr) {
        hilen_stop("out of memory");
    }
    launch->arguments[0] = hilen_process_string(program);
    launch->folder = hilen_process_string(folder);
    if (launch->arguments[0] == nullptr || program.length == 0 || launch->folder == nullptr) {
        return EINVAL;
    }
    const Text *args = (const Text *)arguments->data;
    for (int64_t i = 0; i < arguments->count; i++) {
        launch->arguments[i + 1] = hilen_process_string(args[i].view);
        if (launch->arguments[i + 1] == nullptr) {
            return EINVAL;
        }
    }
    const Text *vars = (const Text *)variables->data;
    for (int64_t i = 0; i < variables->count; i++) {
        TextView entry = vars[i].view;
        const char *equals = memchr(entry.bytes, '=', (size_t)entry.length);
        if (!entry.length || equals == entry.bytes || memchr(entry.bytes, 0, (size_t)entry.length)) {
            return EINVAL;
        }
    }
    for (size_t i = 0; i < count; i++) {
        bool keep = true;
        for (int64_t j = 0; j < variables->count; j++) {
            TextView entry = vars[j].view;
            const char *equals = memchr(entry.bytes, '=', (size_t)entry.length);
            size_t length = equals ? (size_t)(equals - entry.bytes) : (size_t)entry.length;
            if (strncmp(environ[i], entry.bytes, length) == 0 && environ[i][length] == '=') {
                keep = false;
                break;
            }
        }
        if (keep) {
            launch->environment[launch->inherited++] = environ[i];
        }
    }
    size_t next = launch->inherited;
    for (int64_t i = 0; i < variables->count; i++) {
        if (memchr(vars[i].view.bytes, '=', vars[i].view.length))
            launch->environment[next++] = hilen_process_string(vars[i].view);
    }
    launch->path = "/usr/bin:/bin";
    for (size_t i = 0; launch->environment[i] != nullptr; i++) {
        if (strncmp(launch->environment[i], "PATH=", 5) == 0) {
            launch->path = launch->environment[i] + 5;
        }
    }
    return 0;
}

/* Search the child's PATH, including folders relative to its working folder. */
static int hilen_start_child(const Launch *launch, posix_spawn_file_actions_t *actions, pid_t *pid, posix_spawnattr_t *attrs) {
    const char *name = launch->arguments[0];
    if (strchr(name, '/') != nullptr) {
        return posix_spawn(pid, name, actions, attrs, launch->arguments, launch->environment);
    }
    size_t length = strlen(name);
    char *file = malloc(strlen(launch->path) + length + 2);
    if (file == nullptr) {
        hilen_stop("out of memory");
    }
    int error = ENOENT;
    const char *part = launch->path;
    for (;;) {
        size_t size = strcspn(part, ":");
        memcpy(file, part, size);
        if (size > 0) {
            file[size] = '/';
        }
        memcpy(file + size + (size > 0), name, length + 1);
        int status = posix_spawn(pid, file, actions, attrs, launch->arguments, launch->environment);
        if (status == EACCES) {
            error = EACCES;
        } else if (status != ENOENT && status != ENOTDIR) {
            error = status;
            break;
        }
        if (part[size] == 0) {
            break;
        }
        part += size + 1;
    }
    free(file);
    return error;
}

typedef struct Stream {
    int reader;
    int writer;
    hilen_bytes data;
} Stream;

static void hilen_close_stream(int *fd) {
    if (*fd >= 0) {
        close(*fd);
        *fd = -1;
    }
}

static int hilen_redirect(posix_spawn_file_actions_t *actions, Stream *stream, int target) {
    int ends[2] = {};
    if (pipe(ends) != 0) {
        return errno;
    }
    stream->reader = ends[0];
    stream->writer = ends[1];
    if (fcntl(ends[0], F_SETFD, FD_CLOEXEC) < 0 || fcntl(ends[1], F_SETFD, FD_CLOEXEC) < 0) {
        return errno;
    }
    return posix_spawn_file_actions_adddup2(actions, stream->writer, target);
}

/* Drain both pipes while the child runs. Either one can fill first. */
static int hilen_collect(Stream streams[2]) {
    struct pollfd watched[2] = {
        { .fd = streams[0].reader, .events = POLLIN },
        { .fd = streams[1].reader, .events = POLLIN }
    };
    char bytes[16384] = {};
    while (watched[0].fd >= 0 || watched[1].fd >= 0) {
        if (poll(watched, 2, -1) < 0) {
            if (errno == EINTR) {
                continue;
            }
            return errno;
        }
        for (int i = 0; i < 2; i++) {
            if (watched[i].revents == 0) {
                continue;
            }
            ssize_t n = read(watched[i].fd, bytes, sizeof bytes);
            if (n > 0) {
                hilen_add_bytes(&streams[i].data, bytes, (size_t)n);
            } else if (n == 0) {
                watched[i].fd = -1;
            } else if (errno != EINTR) {
                return errno;
            }
        }
    }
    return 0;
}

static int hilen_process(const Launch *launch, bool collect, Stream streams[2], uint8_t *code) {
    posix_spawn_file_actions_t actions = {};
    int error = posix_spawn_file_actions_init(&actions);
    if (error != 0) {
        return error;
    }
    if (launch->folder[0] != 0) {
        error = hilen_add_chdir(&actions, launch->folder);
    }
    pthread_mutex_lock(&spawn_lock);
    if (error == 0 && collect) {
        error = posix_spawn_file_actions_addopen(&actions, STDIN_FILENO, "/dev/null", O_RDONLY, 0);
    }
    for (int i = 0; error == 0 && collect && i < 2; i++) {
        error = hilen_redirect(&actions, &streams[i], i == 0 ? STDOUT_FILENO : STDERR_FILENO);
    }
    pid_t pid = 0;
    if (error == 0) {
        fflush(stdout);
        fflush(stderr);
        error = hilen_start_child(launch, &actions, &pid, NULL);
    }
    pthread_mutex_unlock(&spawn_lock);
    posix_spawn_file_actions_destroy(&actions);
    for (int i = 0; i < 2; i++) {
        hilen_close_stream(&streams[i].writer);
    }
    bool started = error == 0;
    if (started && collect) {
        error = hilen_collect(streams);
    }
    for (int i = 0; i < 2; i++) {
        hilen_close_stream(&streams[i].reader);
    }
    if (started) {
        int status = 0;
        while (waitpid(pid, &status, 0) < 0) {
            if (errno != EINTR) {
                return errno;
            }
        }
        *code = WIFEXITED(status) ? WEXITSTATUS(status) : 1;
    }
    return error;
}

Result_Captured Captured_execute(TextView program, const Array *arguments, TextView folder,
                                 const Array *variables, int32_t collect) {
    Launch launch = {};
    int error = hilen_prepare_launch(&launch, program, arguments, folder, variables);
    Stream streams[2] = {
        { .reader = -1, .writer = -1 },
        { .reader = -1, .writer = -1 }
    };
    Captured result = {};
    if (error == 0) {
        error = hilen_process(&launch, collect, streams, &result.code);
    }
    hilen_release_launch(launch);
    if (error == 0) {
        result.output = Text_new(streams[0].data.bytes, (int64_t)streams[0].data.length);
        result.errors = Text_new(streams[1].data.bytes, (int64_t)streams[1].data.length);
    }
    free(streams[0].data.bytes);
    free(streams[1].data.bytes);
    if (error != 0) {
        Text reason = Text_of_c("cannot run ");
        Text_add_assign(&reason, program);
        Text_add_assign_bytes(&reason, ": ", 2);
        const char *why = strerror(error);
        Text_add_assign_bytes(&reason, why, (int64_t)strlen(why));
        return (Result_Captured){ .tag = RESULT_ERR, .as.Err = { reason } };
    }
    return (Result_Captured){ .tag = RESULT_OK, .as.Ok = { result } };
}

static thread_local int child_error = 0;

const char *hl_child_error() { return strerror(child_error); }

static Array split_arguments(const uint8_t *bytes, size_t count) {
    Array result = {};
    for (size_t i = 0; i < count; i++) result.count += bytes[i] == 0;
    Text *items = calloc(result.count, sizeof *items);
    if (!items && result.count) hilen_stop("out of memory");
    size_t start = 0;
    for (int64_t i = 0; i < result.count; i++) {
        const char *s = (const char *)bytes + start;
        items[i].view = (TextView){s, (int64_t)strlen(s)};
        start += items[i].view.length + 1;
    }
    result.data = (unsigned char *)items;
    return result;
}

static int nonblocking(int fd) {
    int flags = fcntl(fd, F_GETFL);
    return flags < 0 || fcntl(fd, F_SETFL, flags | O_NONBLOCK) < 0 ? errno : 0;
}

static int redirect_path(posix_spawn_file_actions_t *actions, int fd, const char *path) {
    if (!strcmp(path, "inherit")) return 0;
    if (!strcmp(path, "null")) path = "/dev/null";
    int flags = fd == STDIN_FILENO ? O_RDONLY : O_WRONLY | O_CREAT | O_TRUNC;
    return posix_spawn_file_actions_addopen(actions, fd, path, flags, 0600);
}

HilenChild *hl_child_open(const char *program, const uint8_t *args, size_t count,
                          const uint8_t *vars, size_t size, const uint8_t *places, size_t length,
                          int32_t detached) {
    Array paths = split_arguments(places, length);
    if (paths.count != 4) hilen_stop("a child takes a folder and 3 streams");
    const Text *path = (const Text *)paths.data;
    const char *folder = path[0].view.bytes, *in = path[1].view.bytes;
    const char *out_path = path[2].view.bytes, *err_path = path[3].view.bytes;
    free(paths.data);
    Array arguments = split_arguments(args, count);
    Array variables = split_arguments(vars, size);
    Launch launch = {};
    int error = hilen_prepare_launch(&launch, (TextView){program, (int64_t)strlen(program)}, &arguments,
                                     (TextView){folder, (int64_t)strlen(folder)}, &variables);
    free(arguments.data);
    free(variables.data);
    posix_spawn_file_actions_t actions = {};
    if (!error) error = posix_spawn_file_actions_init(&actions);
    bool initialized = !error;
    if (!error && *folder) error = hilen_add_chdir(&actions, folder);
    int input[2] = {-1, -1};
    Stream out = {.reader = -1, .writer = -1}, err = {.reader = -1, .writer = -1};
    pthread_mutex_lock(&spawn_lock);
    if (strcmp(in, "pipe")) {
        if (!error) error = redirect_path(&actions, STDIN_FILENO, in);
    } else {
        if (!error && socketpair(AF_UNIX, SOCK_STREAM, 0, input)) error = errno;
        for (int i = 0; !error && i < 2; i++) {
            if (fcntl(input[i], F_SETFD, FD_CLOEXEC) < 0) error = errno;
        }
#ifdef SO_NOSIGPIPE
        int yes = 1;
        if (!error && setsockopt(input[0], SOL_SOCKET, SO_NOSIGPIPE, &yes, sizeof yes)) error = errno;
#endif
        if (!error) error = posix_spawn_file_actions_adddup2(&actions, input[1], STDIN_FILENO);
    }
    if (!error) error = strcmp(out_path, "pipe") ? redirect_path(&actions, STDOUT_FILENO, out_path) : hilen_redirect(&actions, &out, STDOUT_FILENO);
    if (!error && !strcmp(err_path, "stdout")) {
        error = posix_spawn_file_actions_adddup2(&actions, STDOUT_FILENO, STDERR_FILENO);
    } else if (!error) {
        error = strcmp(err_path, "pipe") ? redirect_path(&actions, STDERR_FILENO, err_path) : hilen_redirect(&actions, &err, STDERR_FILENO);
    }
    if (!error && input[0] >= 0) error = nonblocking(input[0]);
    if (!error && out.reader >= 0) error = nonblocking(out.reader);
    if (!error && err.reader >= 0) error = nonblocking(err.reader);
    pid_t pid = 0;
    posix_spawnattr_t attrs = {};
    bool ready = false;
    if (!error && detached) {
        error = posix_spawnattr_init(&attrs);
        ready = !error;
#ifdef POSIX_SPAWN_SETSID
        if (!error) error = posix_spawnattr_setflags(&attrs, POSIX_SPAWN_SETSID);
#else
        error = ENOTSUP;
#endif
    }
    if (!error) error = hilen_start_child(&launch, &actions, &pid, ready ? &attrs : NULL);
    pthread_mutex_unlock(&spawn_lock);
    if (ready) posix_spawnattr_destroy(&attrs);
    if (initialized) posix_spawn_file_actions_destroy(&actions);
    hilen_release_launch(launch);
    hilen_close_stream(&input[1]);
    hilen_close_stream(&out.writer);
    hilen_close_stream(&err.writer);
    if (error) {
        hilen_close_stream(&input[0]);
        hilen_close_stream(&out.reader);
        hilen_close_stream(&err.reader);
        child_error = error;
        return NULL;
    }
    HilenChild *child = calloc(1, sizeof *child);
    if (!child || pthread_mutex_init(&child->lock, NULL)) hilen_stop("cannot allocate child");
    child->refs = 1;
    child->pid = child->original = pid;
    child->detached = detached;
    child->input = input[0];
    child->output = out.reader;
    child->errors = err.reader;
    return child;
}

void hl_child_retain(HilenChild *child) { child->refs++; }

int32_t hl_child_id(HilenChild *child) { return child->original; }

static void *reap_child(void *raw) {
    pid_t pid = (pid_t)(intptr_t)raw;
    while (waitpid(pid, NULL, 0) < 0 && errno == EINTR) {}
    return NULL;
}

void hl_child_drop(HilenChild *child) {
    if (!child || child->refs-- != 1) return;
    hilen_close_stream(&child->input);
    hilen_close_stream(&child->output);
    hilen_close_stream(&child->errors);
    if (child->pid > 0 && child->detached) {
        pthread_t thread = 0;
        if (!pthread_create(&thread, NULL, reap_child, (void *)(intptr_t)child->pid))
            pthread_detach(thread);
        else reap_child((void *)(intptr_t)child->pid);
    } else if (child->pid > 0) {
        kill(child->pid, SIGKILL);
        while (waitpid(child->pid, NULL, 0) < 0 && errno == EINTR) {}
    }
    pthread_mutex_destroy(&child->lock);
    free(child);
}

static int64_t child_io(ssize_t n) {
    if (n >= 0) return n;
    child_error = errno;
    return errno == EAGAIN || errno == EINTR ? -2 : -1;
}

int64_t hl_child_read(HilenChild *child, int32_t errors, uint8_t *data, size_t count) {
    return child_io(read(errors ? child->errors : child->output, data, count));
}

int64_t hl_child_write(HilenChild *child, const uint8_t *data, size_t count, int64_t offset) {
    pthread_mutex_lock(&child->lock);
    int flags = 0;
#ifdef MSG_NOSIGNAL
    flags = MSG_NOSIGNAL;
#endif
    int64_t n = child_io(send(child->input, data + offset, count - offset, flags));
    pthread_mutex_unlock(&child->lock);
    return n;
}

void hl_child_eof(HilenChild *child) {
    pthread_mutex_lock(&child->lock);
    hilen_close_stream(&child->input);
    pthread_mutex_unlock(&child->lock);
}

int32_t hl_child_signal(HilenChild *child, int32_t force) {
    return hl_child_send(child, force ? SIGKILL : SIGTERM);
}

int32_t hl_child_send(HilenChild *child, int32_t number) {
    pthread_mutex_lock(&child->lock);
    int status = child->pid > 0 ? kill(child->pid, number) : 0;
    if (status) child_error = errno;
    pthread_mutex_unlock(&child->lock);
    return status;
}

int32_t hl_child_poll(HilenChild *child) {
    pthread_mutex_lock(&child->lock);
    int code = child->code;
    if (child->pid > 0) {
        int status = 0;
        pid_t pid = waitpid(child->pid, &status, WNOHANG);
        if (pid > 0) {
            child->pid = 0;
            child->code = code = WIFEXITED(status) ? WEXITSTATUS(status) : 128 + WTERMSIG(status);
        } else if (pid == 0 || errno == EINTR) {
            code = -2;
        } else {
            child_error = errno;
            if (errno == ECHILD) child->pid = 0;
            code = -1;
        }
    }
    pthread_mutex_unlock(&child->lock);
    return code;
}

int32_t hl_group_send(HilenChild *child, int32_t number) {
    pthread_mutex_lock(&child->lock);
    int status = -1;
    if (!child->detached || child->pid <= 0) child_error = EINVAL;
    else {
        status = kill(-child->pid, number);
        if (status) child_error = errno;
    }
    pthread_mutex_unlock(&child->lock);
    return status;
}

HILEN_CALL char *hl_filter(const char *program, const char *operation, const uint8_t *input, size_t count) {
    static const uint8_t paths[] = "\0pipe\0pipe\0pipe";
    HilenChild *child = hl_child_open(program, (const uint8_t *)operation, strlen(operation) + 1,
                                      NULL, 0, paths, sizeof paths, false);
    if (!child) return NULL;
    hilen_bytes result[2] = {};
    struct pollfd fds[] = {{child->output, POLLIN, 0}, {child->errors, POLLIN, 0}, {child->input, POLLOUT, 0}};
    size_t sent = 0;
    int status = 0;
    char *reply = NULL;
    while (fds[0].fd >= 0 || fds[1].fd >= 0 || fds[2].fd >= 0) {
        if (fds[2].fd >= 0 && sent == count) {
            hl_child_eof(child);
            fds[2].fd = -1;
            continue;
        }
        if (poll(fds, 3, -1) < 0) {
            if (errno == EINTR) continue;
            goto done;
        }
        if (fds[2].revents) {
            int64_t n = hl_child_write(child, input, count, sent);
            if (n > 0) sent += n;
            else if (n != -2) {
                hl_child_eof(child);
                fds[2].fd = -1;
            }
        }
        for (int i = 0; i < 2; i++) {
            if (!fds[i].revents) continue;
            uint8_t bytes[16384] = {0};
            int64_t n = hl_child_read(child, i, bytes, sizeof bytes);
            if (n == -1) goto done;
            if (!n) fds[i].fd = -1;
            if (n > 0) hilen_add_bytes(&result[i], (const char *)bytes, (size_t)n);
        }
    }
    while (waitpid(child->pid, &status, 0) < 0) {
        if (errno != EINTR) goto done;
    }
    child->pid = 0;
    bool ok = sent == count && WIFEXITED(status) && !WEXITSTATUS(status);
    hilen_bytes answer = result[ok ? 0 : 1];
    reply = malloc(answer.length + 2);
    if (reply) {
        reply[0] = ok ? '+' : '-';
        if (answer.length) memcpy(reply + 1, answer.bytes, answer.length);
        reply[answer.length + 1] = 0;
    }
done:
    free(result[0].bytes);
    free(result[1].bytes);
    hl_child_drop(child);
    return reply;
}

HILEN_CALL void hl_filter_free(char *value) { free(value); }
