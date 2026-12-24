#include <stdio.h>
#include <stdlib.h>
#include <sys/resource.h>
#include <sys/wait.h>
#include <time.h>
#include <unistd.h>

static double seconds(struct timeval t) {
    return t.tv_sec + t.tv_usec * 1e-6;
}

int main(int argc, char **argv) {
    if (argc < 2) return 1;

    // A fork from Python counts the runner's resident pages in the child's peak.
    struct timespec start, end;
    if (clock_gettime(CLOCK_MONOTONIC, &start)) return 1;
    pid_t pid = fork();
    if (pid < 0) return 1;
    if (pid == 0) {
        if (!freopen("/dev/null", "w", stdout)) _exit(1);
        execvp(argv[1], argv + 1);
        perror(argv[1]);
        _exit(1);
    }
    int status;
    struct rusage usage;
    if (wait4(pid, &status, 0, &usage) < 0) return 1;
    if (clock_gettime(CLOCK_MONOTONIC, &end)) return 1;
    if (!WIFEXITED(status) || WEXITSTATUS(status)) return 1;
    double wall = end.tv_sec - start.tv_sec + (end.tv_nsec - start.tv_nsec) * 1e-9;
    long peak = usage.ru_maxrss;
#ifdef __linux__
    peak *= 1024;
#endif
    printf("%.9f %.6f %ld\n", wall, seconds(usage.ru_utime) + seconds(usage.ru_stime), peak);
    return 0;
}
