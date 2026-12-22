#ifndef TINYOS_H
#define TINYOS_H

#define TINYOS_MAGIC 40
#define TINYOS_PAGES 2
#define TINYOS_TICKS 2

struct BootInfo {
    int magic;
    int pages;
};

enum {
    MEM_FREE = 0,
    MEM_KERNEL = 1,
    MEM_HEAP = 2
};

#endif
