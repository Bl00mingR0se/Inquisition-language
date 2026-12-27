// Inquisition against clang -O0 and -O2, measured on the device itself.
// Run it through run.sh.
#define _GNU_SOURCE
#include <fcntl.h>
#include <sched.h>
#include <signal.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/ptrace.h>
#include <sys/resource.h>
#include <sys/stat.h>
#include <sys/utsname.h>
#include <sys/wait.h>
#include <time.h>
#include <unistd.h>

#define BUILDS 3
static const char *BUILD[BUILDS] = {"inquisition", "clang-O0", "clang-O2"};
static const struct { const char *name; int want; } TEST[] = {
    {"sum", 77}, {"fib", 201}, {"lcg", 185}, {"sieve", 79}, {"mem", 219},
    {"qs", 101}, {"col", 162}, {"fsum", 136}, {"mandel", 105}, {"fsum32", 250}};
#define TESTS ((int)(sizeof TEST / sizeof TEST[0]))
#define MAXRUNS 51

static double now_ms(void) {
    struct timespec t;
    clock_gettime(CLOCK_MONOTONIC, &t);
    return t.tv_sec * 1e3 + t.tv_nsec / 1e6;
}

// runs argv in dir; *kb gets wait4's peak (includes the children it waited for)
static int timed(const char *dir, char *const argv[], double *ms, long *kb) {
    double t = now_ms();
    pid_t p = fork();
    if (p == 0) {
        if (chdir(dir)) _exit(126);
        int n = open("/dev/null", O_WRONLY);
        dup2(n, 1);
        execvp(argv[0], argv);
        _exit(127);
    }
    int st = 0;
    struct rusage ru;
    if (p < 0 || wait4(p, &st, 0, &ru) < 0) return -1;
    if (ms) *ms = now_ms() - t;
    if (kb) *kb = ru.ru_maxrss;
    return WIFEXITED(st) ? WEXITSTATUS(st) : -WTERMSIG(st);
}

// resident memory a program holds as it exits, for programs too small for
// wait4 to count well; -1 when the system does not allow tracing
static long held_kb(const char *dir, char *const argv[]) {
    pid_t p = fork();
    if (p == 0) {
        if (chdir(dir)) _exit(126);
        int n = open("/dev/null", O_WRONLY);
        dup2(n, 1);
        ptrace(PTRACE_TRACEME, 0, 0, 0);
        execv(argv[0], argv);
        _exit(127);
    }
    int st = 0;
    long kb = -1;
    if (p < 0 || waitpid(p, &st, 0) < 0) return -1;
    if (!WIFSTOPPED(st)) return -1;
    ptrace(PTRACE_SETOPTIONS, p, 0, (void *)(long)PTRACE_O_TRACEEXIT);
    ptrace(PTRACE_CONT, p, 0, 0);
    while (waitpid(p, &st, 0) > 0 && !WIFEXITED(st) && !WIFSIGNALED(st)) {
        int sig = WSTOPSIG(st);
        if (st >> 8 == (SIGTRAP | (PTRACE_EVENT_EXIT << 8))) {
            char path[64], line[256];
            snprintf(path, sizeof path, "/proc/%d/smaps_rollup", p);
            FILE *f = fopen(path, "r");
            while (f && fgets(line, sizeof line, f))
                if (!strncmp(line, "Rss:", 4)) sscanf(line + 4, "%ld", &kb);
            if (f) fclose(f);
        }
        ptrace(PTRACE_CONT, p, 0, (void *)(long)(sig == SIGTRAP ? 0 : sig));
    }
    return kb;
}

static int by_value(const void *a, const void *b) {
    double x = *(const double *)a, y = *(const double *)b;
    return x < y ? -1 : x > y;
}

static double median(double *v, int n) {
    qsort(v, n, sizeof *v, by_value);
    return n % 2 ? v[n / 2] : (v[n / 2 - 1] + v[n / 2]) / 2;
}

static int copy(const char *from, const char *to) {
    FILE *a = fopen(from, "rb"), *b = fopen(to, "wb");
    char buf[4096];
    size_t n;
    if (!a || !b) { if (a) fclose(a); if (b) fclose(b); return 1; }
    while ((n = fread(buf, 1, sizeof buf, a)) > 0) fwrite(buf, 1, n, b);
    fclose(a);
    return fclose(b) != 0;
}

// the stages in the order the driver runs them, on work/in.inq
static int inq_compile(const char *root, const char *test, double *ms, long *kb, int measure) {
    static const char *STAGE[4] = {"inq_checker", "inq_lex", "inq_parse", "inq_arm64"};
    char src[1200], dst[1200], work[1100], bin[1200];
    snprintf(work, sizeof work, "%s/work", root);
    snprintf(src, sizeof src, "%s/tests/%s.inq", root, test);
    snprintf(dst, sizeof dst, "%s/in.inq", work);
    const char *junk[4] = {"out.elf", "tok.tmp", "tok2.tmp", "ir.tmp"};
    for (int i = 0; i < 4; i++) {
        snprintf(bin, sizeof bin, "%s/%s", work, junk[i]);
        unlink(bin);
    }
    if (copy(src, dst)) return 1;
    *ms = 0;
    if (measure) *kb = -1;
    for (int i = 0; i < 4; i++) {
        snprintf(bin, sizeof bin, "%s/toolchain/%s", root, STAGE[i]);
        char *argv[] = {bin, 0};
        double one;
        long peak;
        if (timed(work, argv, &one, &peak) != 0) {
            fprintf(stderr, "%s failed on %s.inq\n", STAGE[i], test);
            return 1;
        }
        *ms += one;
        if (measure) {
            // tracing runs the stage a second time on the same input
            long held = held_kb(work, argv);
            if (held < 0) held = peak;
            if (held > *kb) *kb = held;
        }
    }
    return 0;
}

static void pin_fastest(void) {
    int best = -1;
    long top = 0;
    cpu_set_t allowed, set;
    if (sched_getaffinity(0, sizeof allowed, &allowed) != 0) CPU_ZERO(&allowed);
    // the last of the fastest cores (cpu7 on an eight-core phone); CPU=n picks another
    for (int c = 0; c < 64; c++) {
        if (!CPU_ISSET(c, &allowed)) continue;
        char path[96];
        snprintf(path, sizeof path, "/sys/devices/system/cpu/cpu%d/cpufreq/cpuinfo_max_freq", c);
        FILE *f = fopen(path, "r");
        long khz = 0;
        if (f) {
            if (fscanf(f, "%ld", &khz) != 1) khz = 0;
            fclose(f);
        }
        if (khz >= top) { top = khz; best = c; }
    }
    const char *want = getenv("CPU");
    if (want && *want) {
        best = atoi(want);
        top = 0;
    }
    CPU_ZERO(&set);
    if (best >= 0 && best < 64) CPU_SET(best, &set);
    if (best >= 0 && best < 64 && sched_setaffinity(0, sizeof set, &set) == 0) {
        if (top) printf("pinned to cpu%d (%ld MHz)\n", best, top / 1000);
        else printf("pinned to cpu%d\n", best);
    } else {
        printf("not pinned to a core: expect more spread between runs\n");
    }
}

int main(int argc, char **argv) {
    if (argc != 3) { fprintf(stderr, "usage: bench ROOT RUNS\n"); return 2; }
    const char *root = argv[1];
    int runs = atoi(argv[2]);
    if (runs < 1 || runs > MAXRUNS) { fprintf(stderr, "RUNS must be 1 to %d\n", MAXRUNS); return 2; }
    char work[1100], csvpath[1100];
    snprintf(work, sizeof work, "%s/work", root);
    mkdir(work, 0700);
    snprintf(csvpath, sizeof csvpath, "%s/results.csv", root);
    FILE *csv = fopen(csvpath, "w");
    if (!csv) { perror(csvpath); return 1; }
    struct utsname u;
    uname(&u);
    printf("kernel %s %s\n", u.release, u.machine);
    pin_fastest();
    fprintf(csv, "test,build,compile_ms,compile_ram_kb,size_bytes,run_ms,run_min_ms,run_max_ms,run_ram_kb,result\n");
    printf("\n%-7s %-12s %10s %10s %8s %9s %9s  %s\n", "test", "build", "compile ms", "comp RAM", "bytes", "run ms", "run RAM", "result");
    int bad = 0;
    double total[BUILDS] = {0};
    for (int t = 0; t < TESTS; t++) {
        const char *n = TEST[t].name;
        char bin[BUILDS][1200], src[1200], opt[8];
        double cms[BUILDS][MAXRUNS], rms[BUILDS][MAXRUNS];
        long cram[BUILDS] = {-1, -1, -1};
        int built[BUILDS] = {1, 1, 1}, good[BUILDS] = {1, 1, 1};
        snprintf(src, sizeof src, "%s/tests/%s.c", root, n);
        for (int b = 0; b < BUILDS; b++) snprintf(bin[b], sizeof bin[b], "%s/work/%s.%s", root, n, BUILD[b]);
        // the builds take turns, so heat and clock changes hit all of them alike
        for (int r = 0; r < runs; r++) {
            for (int b = 0; b < BUILDS; b++) {
                if (!built[b]) continue;
                long kb = -1;
                if (b == 0) {
                    char out[1200];
                    snprintf(out, sizeof out, "%s/work/out.elf", root);
                    if (inq_compile(root, n, &cms[0][r], &kb, r == 0) || copy(out, bin[0]) || chmod(bin[0], 0700)) built[0] = 0;
                } else {
                    snprintf(opt, sizeof opt, "-O%c", b == 1 ? '0' : '2');
                    char *cc[] = {"clang", opt, "-ffp-contract=off", "-o", bin[b], src, 0};
                    if (timed(root, cc, &cms[b][r], &kb) != 0) built[b] = 0;
                }
                if (r == 0) cram[b] = kb;
            }
        }
        for (int r = 0; r < runs; r++)
            for (int b = 0; b < BUILDS; b++) {
                if (!built[b]) continue;
                char *run[] = {bin[b], 0};
                if (timed(work, run, &rms[b][r], 0) != TEST[t].want) good[b] = 0;
            }
        double med[BUILDS] = {0};
        for (int b = 0; b < BUILDS; b++) {
            if (!built[b]) {
                printf("%-7s %-12s FAILED TO BUILD\n", n, BUILD[b]);
                fprintf(csv, "%s,%s,,,,,,,,build failed\n", n, BUILD[b]);
                bad++;
                continue;
            }
            char *run[] = {bin[b], 0};
            long held = held_kb(work, run);
            if (held < 0) timed(work, run, 0, &held);
            struct stat s;
            long size = stat(bin[b], &s) ? -1 : (long)s.st_size;
            double c = median(cms[b], runs);
            med[b] = median(rms[b], runs);
            const char *res = good[b] ? "ok" : "WRONG EXIT OR CRASH";
            if (!good[b]) bad++;
            printf("%-7s %-12s %10.1f %7ld KB %8ld %9.1f %6ld KB  %s\n", n, BUILD[b], c, cram[b], size, med[b], held, res);
            fprintf(csv, "%s,%s,%.3f,%ld,%ld,%.3f,%.3f,%.3f,%ld,%s\n", n, BUILD[b], c, cram[b], size, med[b], rms[b][0], rms[b][runs - 1], held, res);
        }
        // sum is folded away by two of the builds, so it says nothing about speed
        if (t > 0 && good[0] && good[1] && good[2] && built[0] && built[1] && built[2])
            for (int b = 0; b < BUILDS; b++) total[b] += med[b];
        fflush(stdout);
    }
    fclose(csv);
    if (total[1] > 0 && total[2] > 0)
        printf("\nAll tests but sum, total run time: Inquisition %.0f ms, -O0 %.0f ms, -O2 %.0f ms\nInquisition takes %.2fx as long as -O0 and %.2fx as long as -O2\n",
               total[0], total[1], total[2], total[0] / total[1], total[0] / total[2]);
    printf("\n%s: %d problem(s)\n", bad ? "BENCH FAILED" : "BENCH OK", bad);
    return bad != 0;
}
