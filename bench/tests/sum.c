#include <stdint.h>
int main(void){uint64_t s=0;for(uint64_t i=0;i<50000000;i++)s+=i;return (int)(s%251);}
