// Research-only original adapter. Raw lexical event payloads, not timed.
#include <stdio.h>
#include <stdlib.h>
#include <stdint.h>
#define MINIPGN_IMPLEMENTATION
#include "mpgn.h"
static void emit(unsigned char kind,const char *p,size_t n){
 unsigned char size[4]={(unsigned char)n,(unsigned char)(n>>8),(unsigned char)(n>>16),(unsigned char)(n>>24)};
 if(fputc(kind,stdout)==EOF||fwrite(size,1,4,stdout)!=4||(n&&fwrite(p,1,n,stdout)!=n))exit(4);
}
static void slice(unsigned char kind,MPGN_Slice s){if(s.count<0||(unsigned long long)s.count>UINT32_MAX)exit(5);emit(kind,s.p,(size_t)s.count);}
int main(int argc,char **argv){
 FILE *f=fopen(argv[1],"rb");if(!f)return 1;
 if(fseek(f,0,SEEK_END))return 1;long size=ftell(f);rewind(f);if(size<0)return 1;
 char *b=malloc((size_t)size+1);if(!b)return 1;
 if(fread(b,1,size,f)!=(size_t)size)return 1;fclose(f);b[size]=0;
 char *p=b;unsigned long long line=1,col=1;MPGN_Node n={0};size_t depth=0;
 while(mpgn_parse(&p,&n,&line,&col)){
  switch(n.type){
   case MPGN_Node_Tag:slice('T',n.tag.name);slice('V',n.tag.value);break;
   case MPGN_Node_Move:slice('M',n.move.text);break;
   case MPGN_Node_Comment:slice('C',n.comment);break;
   case MPGN_Node_NAG:slice('N',n.nag);break;
   case MPGN_Node_RAV_Begin:depth++;emit('(',NULL,0);break;
   case MPGN_Node_RAV_End:if(!depth)return 2;depth--;emit(')',NULL,0);break;
   case MPGN_Node_Result:slice('R',n.result.text);break;
   case MPGN_Node_Escape:slice('E',n.escape);break;
   default:return 3;
  }
 }
 int status=(n.type==MPGN_Node_Error||depth)?3:0;free(b);
 return status;
}
