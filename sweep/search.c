/* Test-only: try every mix of blank / drop / write over the spare slots.
   search valid PROG OFF...        every mix must exit and print like the original
   search time PROG TOP OFF...     time every mix, then re-time the TOP fastest */
#define _GNU_SOURCE
#include <fcntl.h>
#include <linux/perf_event.h>
#include <sched.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/stat.h>
#include <sys/syscall.h>
#include <sys/wait.h>
#include <time.h>
#include <unistd.h>

static unsigned char orig[1 << 20], img[1 << 20];
static long size, off[16], nmix = 1;
static int nspot;
static char want_out[4096];
static long want_len;
static int want_status;

static void name(long mix, char *s) {
    int i;
    s[0] = 0;
    for (i = 0; i < nspot; i++, mix /= 3)
        if (mix % 3) sprintf(s + strlen(s), " %ld:%s", off[i], mix % 3 == 1 ? "drop" : "write");
    if (!s[0]) strcpy(s, " untouched");
}

static void build(long mix, const char *path) {
    int i;
    memcpy(img, orig, size);
    for (i = 0; i < nspot; i++, mix /= 3) {
        if (mix % 3 == 1) memcpy(img + off[i], "\x1f\x20\x03\xd5", 4);  /* nop */
        if (mix % 3 == 2) memcpy(img + off[i], "\xe0\x03\x1f\xf8", 4);  /* stur x0,[sp,#-16] */
    }
    int fd = open(path, O_WRONLY | O_CREAT | O_TRUNC, 0755);
    if (fd < 0 || write(fd, img, size) != size) { perror(path); exit(2); }
    close(fd);
}

/* Returns the wait status; *ns gets the run time, out/len the output. */
static int run(const char *path, long long *ns, char *out, long *len) {
    struct timespec a, b;
    char outpath[300];
    int status = 0;
    snprintf(outpath, sizeof outpath, "%s.out", path);
    char full[300];
    snprintf(full, sizeof full, "./%s", path);
    path = full;
    clock_gettime(CLOCK_MONOTONIC, &a);
    pid_t pid = fork();
    if (pid == 0) {
        int in = open("/dev/null", O_RDONLY);
        int fd = open(outpath, O_WRONLY | O_CREAT | O_TRUNC, 0644);
        dup2(in, 0); dup2(fd, 1);
        alarm(20);
        char *runner = getenv("RUNNER");  /* e.g. qemu-aarch64 */
        if (runner) execlp(runner, runner, path, (char *)0);
        else execl(path, path, (char *)0);
        _exit(127);
    }
    if (pid < 0 || waitpid(pid, &status, 0) != pid) { perror("run"); exit(2); }
    clock_gettime(CLOCK_MONOTONIC, &b);
    if (ns) *ns = (b.tv_sec - a.tv_sec) * 1000000000LL + b.tv_nsec - a.tv_nsec;
    if (out) {
        int fd = open(outpath, O_RDONLY);
        *len = read(fd, out, 4096);
        close(fd);
    }
    return status;
}

static int good(const char *path) {
    char out[4096];
    long len;
    int status = run(path, 0, out, &len);
    return status == want_status && len == want_len && !memcmp(out, want_out, len);
}

static void baseline(void) {
    build(0, "s.base");
    want_status = run("s.base", 0, want_out, &want_len);
    if (!WIFEXITED(want_status) || WEXITSTATUS(want_status) == 126 || WEXITSTATUS(want_status) == 127) {
        printf("untouched program did not return cleanly\n");
        exit(2);
    }
    /* control: a broken build must be caught */
    unsigned long long entry, phoff, vaddr, poff;
    memcpy(&entry, orig + 24, 8);
    memcpy(&phoff, orig + 32, 8);
    unsigned short phnum, i;
    memcpy(&phnum, orig + 56, 2);
    for (i = 0; i < phnum; i++) {
        const unsigned char *p = orig + phoff + 56 * i;
        unsigned long long filesz;
        memcpy(&poff, p + 8, 8); memcpy(&vaddr, p + 16, 8); memcpy(&filesz, p + 32, 8);
        if (p[0] == 1 && entry >= vaddr && entry < vaddr + filesz) break;
    }
    if (i == phnum) { printf("no entry segment\n"); exit(2); }
    memcpy(img, orig, size);
    memcpy(img + poff + (entry - vaddr), "\x00\x00\x20\xd4", 4);  /* brk #0 */
    int fd = open("s.control", O_WRONLY | O_CREAT | O_TRUNC, 0755);
    if (write(fd, img, size) != size) exit(2);
    close(fd);
    if (good("s.control")) { printf("control not caught\n"); exit(2); }
}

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
    if (ok && (read(fd[0], cyc, 8) != 8 || read(fd[1], ins, 8) != 8 || !*cyc)) ok = 0;
    for (i = 0; i < 2; i++) if (fd[i] >= 0) close(fd[i]);
    return ok;
}

static int cmp(const void *a, const void *b) {
    long long x = *(const long long *)a, y = *(const long long *)b;
    return (x > y) - (x < y);
}

int main(int argc, char **argv) {
    if (argc < 4) return 2;
    int timing = !strcmp(argv[1], "time"), top = timing ? atoi(argv[3]) : 0, i;
    FILE *f = fopen(argv[2], "rb");
    if (!f) { perror(argv[2]); return 2; }
    size = fread(orig, 1, sizeof orig, f);
    fclose(f);
    for (i = timing ? 4 : 3; i < argc; i++) {
        off[nspot] = atol(argv[i]);
        if (off[nspot] < 0 || off[nspot] + 4 > size) return 2;
        nspot++;
        nmix *= 3;
    }
    baseline();
    long ncpu = sysconf(_SC_NPROCESSORS_ONLN), m;

    if (!timing) {
        long w;
        for (w = 0; w < ncpu; w++)
            if (fork() == 0) {
                char path[32], s[512];
                int bad = 0;
                snprintf(path, sizeof path, "s.%ld", w);
                for (m = w; m < nmix; m += ncpu) {
                    build(m, path);
                    if (!good(path)) { name(m, s); printf("BAD%s\n", s); bad = 1; fflush(stdout); }
                }
                fflush(stdout);
                _exit(bad);
            }
        int status, bad = 0;
        while (wait(&status) > 0) if (!WIFEXITED(status) || WEXITSTATUS(status)) bad = 1;
        printf("%s: %ld mixes checked, %s\n", argv[2], nmix, bad ? "SOME FAILED" : "all valid");
        return bad;
    }

    cpu_set_t set;
    CPU_ZERO(&set);
    CPU_SET(ncpu - 1, &set);
    if (sched_setaffinity(0, sizeof set, &set)) { perror("pin"); return 2; }
    long long *best = malloc(nmix * sizeof *best), t;
    long *order = malloc(nmix * sizeof *order);
    for (m = 0; m < nmix; m++) { order[m] = m; best[m] = -1; }
    srand(1);
    int r;
    for (r = 0; r < 3; r++) {
        for (m = nmix - 1; m > 0; m--) {
            long j = rand() % (m + 1), k = order[m];
            order[m] = order[j]; order[j] = k;
        }
        for (m = 0; m < nmix; m++) {
            build(order[m], "s.t");
            run("s.t", &t, 0, 0);
            if (best[order[m]] < 0 || t < best[order[m]]) best[order[m]] = t;
        }
    }
    /* What each spot does on its own, averaged over every mix of the others. */
    long long *diff = malloc(nmix * sizeof *diff);
    long step = 1;
    printf("%s: %ld mixes screened\n", argv[2], nmix);
    printf("per spot, middle of the change across all mixes of the other spots:\n");
    for (i = 0; i < nspot; i++, step *= 3) {
        int v;
        for (v = 1; v <= 2; v++) {
            long k = 0;
            for (m = 0; m < nmix; m++)
                if (m / step % 3 == 0) diff[k++] = best[m + v * step] - best[m];
            qsort(diff, k, sizeof *diff, cmp);
            printf("  %ld:%-5s %+5.1f%%\n", off[i], v == 1 ? "drop" : "write",
                   100.0 * diff[k / 2] / best[0]);
        }
    }
    /* finalists: three untouched copies, every single change, the TOP mixes */
    static long pick[64];
    static long long times[64][31];
    static char path[64][32];
    long n = 0;
    pick[n++] = 0; pick[n++] = 0; pick[n++] = 0;
    for (i = 0, step = 1; i < nspot; i++, step *= 3) { pick[n++] = step; pick[n++] = 2 * step; }
    int singles = n;
    for (i = 0; i < top && n < 64; ) {
        long low = -1, j;
        for (m = 1; m < nmix; m++)
            if (best[m] >= 0 && (low < 0 || best[m] < best[low])) low = m;
        if (low < 0) break;
        best[low] = -1;
        for (j = 3; j < singles && pick[j] != low; j++) ;
        if (j == singles) { pick[n++] = low; i++; }
    }
    for (i = 0; i < n; i++) { snprintf(path[i], 32, "s.f%d", i); build(pick[i], path[i]); }
    for (r = 0; r < 31; r++)
        for (i = 0; i < n; i++) {
            int k = r & 1 ? n - 1 - i : i;
            run(path[k], &times[k][r], 0, 0);
        }
    for (i = 0; i < n; i++) qsort(times[i], 31, sizeof times[i][0], cmp);
    double pct[64], noise = 0.2;
    for (i = 0; i < n; i++) {
        pct[i] = 100.0 * (times[i][15] - times[0][15]) / times[0][15];
        if (i < 3 && pct[i] > noise) noise = pct[i];
        if (i < 3 && -pct[i] > noise) noise = -pct[i];
    }
    printf("finalists, median of 31; anything within %.1f%% is noise:\n", noise);
    for (i = 0; i < n; i++) {
        char name_[512];
        name(pick[i], name_);
        unsigned long long c[5], in[5];
        long long cs[5], ins[5];
        int k, ok = 1;
        for (k = 0; k < 5 && ok; k++) {
            ok = count(path[i], &c[k], &in[k]);
            if (ok) { cs[k] = c[k]; ins[k] = in[k]; }
        }
        if (!good(path[i])) { printf("BROKEN |%s\n", name_); return 1; }
        printf("%7.1f ms %+5.1f%% %-5s", times[i][15] / 1e6, pct[i],
               pct[i] < -noise ? "FAST" : pct[i] > noise ? "slow" : "noise");
        if (ok) {
            qsort(cs, 5, sizeof *cs, cmp); qsort(ins, 5, sizeof *ins, cmp);
            printf(" cycles %lld instructions %lld", cs[2], ins[2]);
        } else printf(" (no cycle counter)");
        /* sum of the parts, each measured on its own */
        long rest = pick[i];
        int parts = 0, j;
        double sum = 0;
        for (j = 0; j < nspot; j++, rest /= 3)
            if (rest % 3) { sum += pct[3 + 2 * j + rest % 3 - 1]; parts++; }
        if (parts > 1) printf(" | parts add to %+.1f%%", sum);
        printf(" |%s\n", name_);
    }
    return 0;
}
