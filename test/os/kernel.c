#include "tinyos.h"

int pmm_check(int pages) {
    int ok = 0;
    for (int i = 0; i < pages; i++) {
        switch (i) {
            case 0:
                ok = ok + MEM_KERNEL;
                break;
            case 1:
                ok = ok + MEM_KERNEL;
                break;
            default:
                break;
        }
    }
    return ok;
}

int sched_tick(int ticks) {
    int ran = 0;
    while (ran < ticks) {
        ran = ran + 1;
    }
    return ran;
}

int ipc_checksum(int magic, int mem_ok, int tick_ok) {
    if (mem_ok == TINYOS_PAGES) {
        if (tick_ok == TINYOS_TICKS) {
            return magic + mem_ok;
        }
    }
    return 0;
}

int kmain(int magic, int pages) {
    int mem_ok = pmm_check(pages);
    int tick_ok = sched_tick(TINYOS_TICKS);
    return ipc_checksum(magic, mem_ok, tick_ok);
}

int main() {
    return kmain(TINYOS_MAGIC, TINYOS_PAGES);
}
