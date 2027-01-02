#include "hilen_machine.h"
#if defined(__ENVIRONMENT_MAC_OS_X_VERSION_MIN_REQUIRED__)
#include <errno.h>
#include <fcntl.h>
#include <poll.h>
#include <signal.h>
#include <stdbool.h>
#include <stdlib.h>
#include <string.h>
#include <sys/ioctl.h>
#include <sys/wait.h>
#include <unistd.h>
#include <crt_externs.h>

static _Thread_local int terminal_error;

HILEN_CALL const char* hl_pty_child_error(void) {
    return strerror(terminal_error);
}

static char **terminal_unpack(const uint8_t *bytes, size_t count) {
    size_t entries = 0;
    for (size_t i = 0; i < count; i++) {
        if (bytes[i] == 0) entries++;
    }
    char **values = calloc(entries + 1, sizeof(*values));
    if (!values) return NULL;
    size_t start = 0;
    size_t index = 0;
    for (size_t i = 0; i < count; i++) {
        if (bytes[i] == 0) {
            values[index++] = (char *)bytes + start;
            start = i + 1;
        }
    }
    return values;
}

static void terminal_exec(int master, int slave, int error_fd, const char *folder,
                          char **argv, char **paths, char **envp) {
    close(master);
    if (setsid() == -1 || ioctl(slave, TIOCSCTTY, 0) == -1) goto failed;
    for (int fd = 0; fd < 3; fd++) {
        if (dup2(slave, fd) == -1 || fcntl(fd, F_SETFD, 0) == -1) goto failed;
    }
    if (slave > 2) close(slave);
    if (chdir(folder) == -1) goto failed;

    sigset_t empty;
    sigemptyset(&empty);
    sigprocmask(SIG_SETMASK, &empty, NULL);
    struct sigaction action = { .sa_handler = SIG_DFL };
    sigemptyset(&action.sa_mask);
    const int signals[] = { SIGHUP, SIGINT, SIGQUIT, SIGPIPE, SIGTERM, SIGCHLD,
                            SIGTSTP, SIGTTIN, SIGTTOU, SIGWINCH };
    for (size_t i = 0; i < sizeof(signals) / sizeof(*signals); i++) {
        sigaction(signals[i], &action, NULL);
    }

    bool denied = false;
    for (size_t i = 0; paths[i]; i++) {
        execve(paths[i], argv, envp);
        if (errno == EACCES) {
            denied = true;
        } else if (errno != ENOENT && errno != ENOTDIR) {
            goto failed;
        }
    }
    errno = denied ? EACCES : ENOENT;

failed:;
    int reason = errno;
    ssize_t sent;
    do {
        sent = write(error_fd, &reason, sizeof(reason));
    } while (sent == -1 && errno == EINTR);
    _exit(127);
}

static int terminal_grid_size(int fd, int columns, int rows, int width, int height) {
    struct winsize size = {
        .ws_row = (unsigned short)rows,
        .ws_col = (unsigned short)columns,
        .ws_xpixel = (unsigned short)width,
        .ws_ypixel = (unsigned short)height
    };
    return ioctl(fd, TIOCSWINSZ, &size);
}

HILEN_CALL TerminalPty* hl_pty_child_launch(int32_t master, int32_t slave, const char *folder,
                               const uint8_t *args, size_t args_count,
                               const uint8_t *names, size_t names_count,
                               int32_t columns, int32_t rows) {
    TerminalPty *pty = calloc(1, sizeof(*pty));
    char **argv = terminal_unpack(args, args_count);
    char **paths = terminal_unpack(names, names_count);
    char **base = *_NSGetEnviron();
    size_t count = 0;
    while (base[count]) count++;
    char **envp = calloc(count + 3, sizeof(*envp));
    int report[2] = { -1, -1 };
    int fd = -1;
    int reason = ENOMEM;
    if (!pty || !argv || !paths || !envp) goto done;

    size_t used = 0;
    for (size_t i = 0; i < count; i++) {
        if (strncmp(base[i], "TERM=", 5) != 0 && strncmp(base[i], "COLORTERM=", 10) != 0) {
            envp[used++] = base[i];
        }
    }
    envp[used++] = "TERM=xterm-256color";
    envp[used] = "COLORTERM=truecolor";

    reason = 0;
    if (terminal_grid_size(master, columns, rows, 0, 0) == -1 ||
        (fd = fcntl(master, F_DUPFD_CLOEXEC, 3)) == -1 ||
        fcntl(fd, F_SETFL, O_NONBLOCK) == -1 ||
        pipe(report) == -1 ||
        fcntl(report[0], F_SETFD, FD_CLOEXEC) == -1 ||
        fcntl(report[1], F_SETFD, FD_CLOEXEC) == -1) {
        reason = errno;
        goto done;
    }
    pid_t pid = fork();
    if (pid == -1) {
        reason = errno;
        goto done;
    }
    if (pid == 0) {
        close(report[0]);
        terminal_exec(master, slave, report[1], folder, argv, paths, envp);
    }

    close(report[1]);
    report[1] = -1;
    ssize_t received;
    do {
        received = read(report[0], &reason, sizeof(reason));
    } while (received == -1 && errno == EINTR);
    if (received != 0) {
        if (received != sizeof(reason)) reason = EIO;
        kill(pid, SIGKILL);
        while (waitpid(pid, NULL, 0) == -1 && errno == EINTR) {}
        goto done;
    }
    pty->refs = 1;
    pty->fd = fd;
    pty->pid = pid;
    pty->status = -2;
    fd = -1;

done:
    if (fd != -1) close(fd);
    if (report[0] != -1) close(report[0]);
    if (report[1] != -1) close(report[1]);
    free(argv);
    free(paths);
    free(envp);
    if (reason) {
        free(pty);
        terminal_error = reason;
        return NULL;
    }
    return pty;
}

HILEN_CALL void hl_pty_child_retain(TerminalPty *pty) {
    pty->refs++;
}

HILEN_CALL void hl_pty_child_drop(TerminalPty *pty) {
    if (--pty->refs != 0) return;
    close(pty->fd);
    if (pty->pid > 0) {
        kill(-pty->pid, SIGKILL);
        kill(pty->pid, SIGKILL);
        while (waitpid(pty->pid, NULL, 0) == -1 && errno == EINTR) {}
    }
    free(pty);
}

HILEN_CALL int64_t hl_pty_child_read(TerminalPty *pty, uint8_t *buffer, size_t size, int32_t wait) {
    struct pollfd ready = { .fd = pty->fd, .events = POLLIN };
    int state = poll(&ready, 1, wait);
    if (state == 0 || (state == -1 && errno == EINTR)) return -2;
    if (state == -1) {
        terminal_error = errno;
        return -1;
    }
    ssize_t count = read(pty->fd, buffer, size);
    if (count >= 0) return count;
    if (errno == EIO) return 0;
    if (errno == EAGAIN || errno == EINTR) return -2;
    terminal_error = errno;
    return -1;
}

HILEN_CALL int64_t hl_pty_child_write(TerminalPty *pty, const uint8_t *bytes, size_t size, int64_t offset) {
    ssize_t count = write(pty->fd, bytes + offset, size - (size_t)offset);
    if (count >= 0) return count;
    if (errno == EAGAIN || errno == EINTR) return 0;
    if (errno == EIO || errno == EPIPE) return -2;
    terminal_error = errno;
    return -1;
}

HILEN_CALL int32_t hl_pty_child_resize(TerminalPty *pty, int32_t columns, int32_t rows,
                            int32_t width, int32_t height) {
    if (terminal_grid_size(pty->fd, columns, rows, width, height) == 0) return 0;
    terminal_error = errno;
    return -1;
}

HILEN_CALL int32_t hl_pty_child_status(TerminalPty *pty) {
    if (pty->pid <= 0) return pty->status;
    int status;
    pid_t child = waitpid(pty->pid, &status, WNOHANG);
    if (child == 0 || (child == -1 && errno == EINTR)) return -2;
    if (child == -1) {
        terminal_error = errno;
        if (errno == ECHILD) pty->pid = 0;
        return -1;
    }
    pty->pid = 0;
    pty->status = WIFEXITED(status) ? WEXITSTATUS(status) : 256 + WTERMSIG(status);
    return pty->status;
}

HILEN_CALL int32_t hl_pty_child_pid(TerminalPty *pty) {
    return pty->pid;
}

#else
HILEN_CALL const char* hl_pty_child_error(void) { return "local terminal sessions unavailable"; }
HILEN_CALL TerminalPty* hl_pty_child_launch(int32_t master, int32_t slave, const char *folder,
                               const uint8_t *args, size_t args_count,
                               const uint8_t *names, size_t names_count,
                               int32_t columns, int32_t rows) { return NULL; }
HILEN_CALL void hl_pty_child_retain(TerminalPty *pty) {  }
HILEN_CALL void hl_pty_child_drop(TerminalPty *pty) {  }
HILEN_CALL int64_t hl_pty_child_read(TerminalPty *pty, uint8_t *buffer, size_t size, int32_t wait) { return -1; }
HILEN_CALL int64_t hl_pty_child_write(TerminalPty *pty, const uint8_t *bytes, size_t size, int64_t offset) { return -1; }
HILEN_CALL int32_t hl_pty_child_resize(TerminalPty *pty, int32_t columns, int32_t rows,
                            int32_t width, int32_t height) { return -1; }
HILEN_CALL int32_t hl_pty_child_status(TerminalPty *pty) { return -1; }
HILEN_CALL int32_t hl_pty_child_pid(TerminalPty *pty) { return -1; }
#endif
