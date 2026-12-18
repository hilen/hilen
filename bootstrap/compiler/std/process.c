#define _GNU_SOURCE
#define _DARWIN_C_SOURCE

#include <errno.h>
#include <fcntl.h>
#include <poll.h>
#include <spawn.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/wait.h>
#include <unistd.h>

#include "memory.h"
#include "process.h"

extern char **environ;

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
        if (equals == nullptr || equals == entry.bytes || memchr(entry.bytes, 0, (size_t)entry.length)) {
            return EINVAL;
        }
    }
    for (size_t i = 0; i < count; i++) {
        bool keep = true;
        for (int64_t j = 0; j < variables->count; j++) {
            TextView entry = vars[j].view;
            const char *equals = memchr(entry.bytes, '=', (size_t)entry.length);
            if (strncmp(environ[i], entry.bytes, (size_t)(equals - entry.bytes) + 1) == 0) {
                keep = false;
                break;
            }
        }
        if (keep) {
            launch->environment[launch->inherited++] = environ[i];
        }
    }
    for (int64_t i = 0; i < variables->count; i++) {
        launch->environment[launch->inherited + i] = hilen_process_string(vars[i].view);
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
static int hilen_start_child(const Launch *launch, posix_spawn_file_actions_t *actions, pid_t *pid) {
    const char *name = launch->arguments[0];
    if (strchr(name, '/') != nullptr) {
        return posix_spawn(pid, name, actions, nullptr, launch->arguments, launch->environment);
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
        int status = posix_spawn(pid, file, actions, nullptr, launch->arguments, launch->environment);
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
        error = posix_spawn_file_actions_addchdir_np(&actions, launch->folder);
    }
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
        error = hilen_start_child(launch, &actions, &pid);
    }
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
                                 const Array *variables, bool collect) {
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
