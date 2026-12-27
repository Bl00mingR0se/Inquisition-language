int main(void){float x=1.0f,s=0.0f;for(long i=0;i<30000000;i++){x=x*0.999f+0.5f;s=s*0.5f+x/3.0f;}return (int)((long)(s*1000.0f)%251);}
