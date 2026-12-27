int main(int argc, char **argv){ (void)argv; long best = 0, bestn = 0, lim = 300000L + argc - 1;
 for (long n = 1; n < lim; n++) { long x = n, steps = 1; while (x != 1) { if (x % 2 == 0) x = x / 2; else x = x * 3 + 1; steps++; } if (steps > best) { best = steps; bestn = n; } }
 return (int)((best + bestn) % 256); }
