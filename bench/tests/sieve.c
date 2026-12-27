#include <sys/mman.h>
int main(int argc, char **argv){ (void)argv; long n = 20000000L + argc - 1; unsigned char *b = mmap(0, n + 1, 3, 0x22, -1, 0);
 for (long i = 2; i * i <= n; i++) if (b[i] == 0) for (long j = i * i; j <= n; j += i) b[j] = 1;
 long c = 0; for (long i = 2; i <= n; i++) if (b[i] == 0) c++; return (int)(c % 256); }
