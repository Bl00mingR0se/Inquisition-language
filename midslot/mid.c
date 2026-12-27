/* Test only: median chip cycles of every file in v/list, order rotating.
   Every run must exit 105. */
#define _GNU_SOURCE
#include <fcntl.h>
#include <linux/perf_event.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/syscall.h>
#include <sys/wait.h>
#include <unistd.h>

static int last_status;
/* Cycles and instructions of one run, from the chip's own counters. */
static int count(const char *path, unsigned long long *cyc, unsigned long long *ins) {
    char full[300], c = 0;
    int go[2], fd[2], i, ok = 1, status;
    snprintf(full, sizeof full, "./%s", path);
    if (pipe(go)) return 0;
    pid_t pid = fork();
    if (pid == 0) {
        close(go[1]);
        if (read(go[0], &c, 1) != 1) _exit(127);
        int null = open("/dev/null", O_RDWR);
        dup2(null, 0); dup2(null, 1);
        execl(full, full, (char *)0);
        _exit(127);
    }
    for (i = 0; i < 2; i++) {
        struct perf_event_attr a;
        memset(&a, 0, sizeof a);
        a.size = sizeof a;
        a.type = PERF_TYPE_HARDWARE;
        a.config = i ? PERF_COUNT_HW_INSTRUCTIONS : PERF_COUNT_HW_CPU_CYCLES;
        a.disabled = 1; a.enable_on_exec = 1; a.exclude_kernel = 1; a.exclude_hv = 1;
        fd[i] = syscall(SYS_perf_event_open, &a, pid, -1, -1, 0);
        if (fd[i] < 0) ok = 0;
    }
    if (write(go[1], &c, 1) != 1) ok = 0;
    close(go[0]); close(go[1]);
    waitpid(pid, &status, 0);
    last_status = status;
    if (ok && (read(fd[0], cyc, 8) != 8 || read(fd[1], ins, 8) != 8 || !*cyc)) ok = 0;
    for (i = 0; i < 2; i++) if (fd[i] >= 0) close(fd[i]);
    return ok;
}

#define MAXF 200
#define MAXR 101
static char names[MAXF][32];
static unsigned long long got[MAXF][MAXR];
static int cmp(const void *a, const void *b) {
    unsigned long long x = *(const unsigned long long *)a, y = *(const unsigned long long *)b;
    return (x > y) - (x < y);
}
int main(int argc, char **argv) {
    int rounds = argc > 1 ? atoi(argv[1]) : 41, n = 0, r, i;
    FILE *f = fopen("v/list", "r");
    if (!f || rounds > MAXR) return 2;
    while (n < MAXF && fscanf(f, "%29s", names[n]) == 1) n++;
    for (r = 0; r < rounds; r++)
        for (i = 0; i < n; i++) {
            int k = (i + r * 7) % n, status = 0;
            char path[64];
            unsigned long long ins;
            snprintf(path, sizeof path, "v/%s", names[k]);
            last_status = 0;
            if (!count(path, &got[k][r], &ins)) { fprintf(stderr, "no counters for %s\n", path); return 2; }
            status = last_status;
            if (!WIFEXITED(status) || WEXITSTATUS(status) != 105) { fprintf(stderr, "WRONG %s: status %d\n", path, status); return 1; }
        }
    for (i = 0; i < n; i++) {
        qsort(got[i], rounds, sizeof got[i][0], cmp);
        printf("%s %llu\n", names[i], got[i][rounds / 2]);
    }
    return 0;
}
