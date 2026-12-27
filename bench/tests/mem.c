#include <sys/mman.h>
int main(int argc, char **argv){ (void)argv; long n = 8388608L + argc - 1; long *a = mmap(0, n * 8, 3, 0x22, -1, 0);
 for (long i = 0; i < n; i++) a[i] = i * 3 + 1;
 long s = 0; for (int k = 0; k < 8; k++) for (long i = 0; i < n; i++) s += a[i];
 return (int)((s / 1000003) % 256); }
