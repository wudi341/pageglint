// Linux-only test instrument. No part of this file is linked into pageglint.
#define _GNU_SOURCE
#include <errno.h>
#include <fcntl.h>
#include <linux/mman.h>
#include <spawn.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/resource.h>
#include <sys/stat.h>
#include <sys/syscall.h>
#include <sys/wait.h>
#include <time.h>
#include <unistd.h>

static void check(int result, const char *operation) {
    if (result < 0) {
        perror(operation);
        exit(1);
    }
}

static uint64_t cached(int fd, uint64_t start, uint64_t len) {
    struct cachestat_range range = {.off = start, .len = len};
    struct cachestat stat = {0};
    check(syscall(SYS_cachestat, fd, &range, &stat, 0), "cachestat");
    return stat.nr_cache;
}

static void reference(const char *path) {
    int fd = open(path, O_RDONLY | O_CLOEXEC);
    check(fd, "open");
    struct stat st;
    check(fstat(fd, &st), "fstat");
    long page = sysconf(_SC_PAGESIZE);
    if (page <= 0 || !S_ISREG(st.st_mode)) exit(1);
    uint64_t size = st.st_size;
    uint64_t pages = (size + page - 1) / page;
    uint64_t hot = size ? cached(fd, 0, size) : 0;
    uint64_t bytes = hot * page;
    if (size % page && cached(fd, size - 1, 1))
        bytes -= page - size % page;
    check(close(fd), "close");
    printf("%lu %lu %lu\n", (unsigned long)pages, (unsigned long)hot, (unsigned long)bytes);
}

static int64_t nanos(void) {
    struct timespec ts;
    check(clock_gettime(CLOCK_MONOTONIC, &ts), "clock_gettime");
    return ts.tv_sec * INT64_C(1000000000) + ts.tv_nsec;
}

int main(int argc, char **argv) {
    if (argc < 3) return 2;
    if (!strcmp(argv[1], "reference")) {
        reference(argv[2]);
        return 0;
    }
    // Spawn from a small C process so wait4 does not include a Python heap.
    int sink = open("/dev/null", O_WRONLY);
    check(sink, "open");
    int report = fcntl(STDOUT_FILENO, F_DUPFD_CLOEXEC, 3);
    check(report, "dup");
    check(dup2(sink, STDOUT_FILENO), "dup2");
    check(close(sink), "close");
    pid_t pid;
    int64_t start = nanos();
    int rc = posix_spawn(&pid, argv[1], NULL, NULL, argv + 1, environ);
    if (rc) {
        errno = rc;
        check(-1, "spawn");
    }
    int status;
    struct rusage usage;
    check(wait4(pid, &status, 0, &usage), "wait4");
    double elapsed_ms = (nanos() - start) / 1e6;
    if (!WIFEXITED(status) || WEXITSTATUS(status) != 0) return 1;
    dprintf(report, "%.6f %ld\n", elapsed_ms, usage.ru_maxrss);
    check(close(report), "close");
    return 0;
}
