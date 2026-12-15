// Original MIT benchmark adapter using public minipgn API.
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
 uint64_t games=0,tags=0,sans=0,nags=0,comments=0,variations=0,outcomes=0,depth=0;
 struct timespec t,z;clock_gettime(CLOCK_MONOTONIC,&t);
 while(mpgn_parse(&p,&node,&line,&col)){
  switch(node.type){
   case MPGN_Node_Move:sans++;if(node.move.csm)nags++;break;
   case MPGN_Node_Tag:tags++;break;
   case MPGN_Node_Comment:comments++;break;
   case MPGN_Node_NAG:nags++;break;
   case MPGN_Node_RAV_Begin:depth++;variations++;break;
   case MPGN_Node_RAV_End:if(!depth)return 2;depth--;break;
   case MPGN_Node_Result:outcomes++;if(!depth)games++;break;
   default:break;
  }
 }
 if(node.type==MPGN_Node_Error||depth)return 3;
 clock_gettime(CLOCK_MONOTONIC,&z);
 uint64_t ns=(uint64_t)((z.tv_sec-t.tv_sec)*1000000000LL+z.tv_nsec-t.tv_nsec);
 printf("{\"games\":%"PRIu64",\"tags\":%"PRIu64",\"sans\":%"PRIu64",\"nags\":%"PRIu64",\"comments\":%"PRIu64",\"variations\":%"PRIu64",\"outcomes\":%"PRIu64",\"ns\":%"PRIu64"}\n",games,tags,sans,nags,comments,variations,outcomes,ns);free(b);
}
