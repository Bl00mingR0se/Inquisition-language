int main(void){double x=1.0,s=0.0;for(long i=0;i<30000000;i++){x=x*0.9999999+0.5;s=s+x/3.0;}return (int)((long)s%251);}
