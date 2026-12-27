int main(int argc, char **argv){ (void)argv; long x = 12345, n = 50000000L + argc - 1; for (long i = 0; i < n; i++) x = (x * 1103515245L + 12345L) % 2147483648L; return (int)(x % 256); }
