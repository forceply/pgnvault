#define _POSIX_C_SOURCE 200809L
#include <stdio.h>
#include <stdlib.h>
#include <stdint.h>
#include <inttypes.h>
#include <time.h>
#define MINIPGN_IMPLEMENTATION
#include "mpgn.h"
int main(int argc,char **argv){
 FILE *f=fopen(argv[1],"rb");if(!f)return 1;
 fseek(f,0,SEEK_END);long size=ftell(f);rewind(f);if(size<0)return 1;
 char *b=malloc((size_t)size+1);if(!b)return 1;
 if(fread(b,1,size,f)!=(size_t)size)return 1;
 fclose(f);b[size]=0;char *p=b;
 unsigned long long line=1,col=1;MPGN_Node node={0};
 uint64_t games=0,plies=0,all=0,n=0,depth=0,errors=0,fp=14695981039346656037ULL;
 struct timespec t,z;clock_gettime(CLOCK_MONOTONIC,&t);
 while(mpgn_parse(&p,&node,&line,&col)){
  switch(node.type){
   case MPGN_Node_Move:all++;if(!depth){n++;plies++;}break;
   case MPGN_Node_RAV_Begin:depth++;break;
   case MPGN_Node_RAV_End:if(!depth)errors++;else depth--;break;
   case MPGN_Node_Result:if(!depth){games++;fp=(fp^n)*1099511628211ULL;n=0;}break;
   default:break;
  }
 }
 if(node.type==MPGN_Node_Error||depth||n)errors++;
 clock_gettime(CLOCK_MONOTONIC,&z);
 uint64_t ns=(uint64_t)((z.tv_sec-t.tv_sec)*1000000000LL+z.tv_nsec-t.tv_nsec);
 printf("{\"games\":%"PRIu64",\"plies\":%"PRIu64",\"all_plies\":%"PRIu64",\"errors\":%"PRIu64",\"fingerprint\":%"PRIu64",\"ns\":%"PRIu64"}\n",games,plies,all,errors,fp,ns);free(b);
}
