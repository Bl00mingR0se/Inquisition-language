#include <sys/mman.h>
static void qs(long *a, long lo, long hi){ while (lo < hi) { long p = a[(lo + hi) / 2], i = lo, j = hi;
  while (i <= j) { while (a[i] < p) i++; while (a[j] > p) j--; if (i <= j) { long t = a[i]; a[i] = a[j]; a[j] = t; i++; j--; } }
  if (j - lo < hi - i) { qs(a, lo, j); lo = i; } else { qs(a, i, hi); hi = j; } } }
int main(int argc, char **argv){ (void)argv; long n = 1000000L + argc - 1; long *a = mmap(0, n * 8, 3, 0x22, -1, 0); long x = 12345;
 for (long i = 0; i < n; i++) { x = (x * 1103515245L + 12345L) % 2147483648L; a[i] = x; }
 qs(a, 0, n - 1); long ok = 1; for (long i = 1; i < n; i++) if (a[i - 1] > a[i]) ok = 0;
 return (int)((ok * 100 + a[0] % 7 + a[n / 2] % 11 + a[n - 1] % 13) % 256); }
