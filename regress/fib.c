static long fib(long n){ return n < 2 ? n : fib(n-1) + fib(n-2); }
int main(int argc, char **argv){ (void)argv; return (int)(fib(35 + argc - 1) % 256); }
