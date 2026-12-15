#include <pgn/pgn.h>
#include <stdio.h>
int main(void) {
 const char *inputs[]={
 "[Event \"E\"]\n\n1. e4 e5 1-0\n\n",
 "[Event \"E\"]\n\n1. e4 e5 *\n\n",
 "[Event \"E\"]\n\n1. e4 (1. d4) e5 1-0\n\n",
 "[Event \"E\"]\n\n1. e4 {comment} e5 1-0\n\n",
 "[Event \"E\"]\n\n1. e4 $1 e5 1-0\n\n"};
 const char *names[]={"decisive","unknown","variation","brace-comment","nag"};
 for(int i=0;i<5;i++){
 const char *start=inputs[i],*p=start;
 pgnTag tags[256]; pgnMove moves[4096]; uintptr_t nt=256,nm=4096;
 int a=pgnTags(&p,tags,&nt),b=-1;
 if(!a)b=pgnMoves(&p,moves,&nm);
 printf("%s tag_status=%d move_status=%d tags=%lu returned_items=%lu consumed=%ld\n",names[i],a,b,(unsigned long)nt,(unsigned long)nm,(long)(p-start));
 }
}
