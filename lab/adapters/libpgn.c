// MIT lab adapter using the pinned libpgn public data types and parser API.
// Full materialized move tree profile; count mainline and all alternative plies.
#define _POSIX_C_SOURCE 200809L
#include <stdio.h>
#include <stdint.h>
#include <inttypes.h>
#include <stdlib.h>
#include <ctype.h>
#include <time.h>
#include "pgn.h"
static uint64_t walk(pgn_moves_t *moves,int tree){
    uint64_t n=0;
    if(!moves)return 0;
    for(size_t i=0;i<moves->length;i++){
        pgn_move_t *pair[2]={&moves->values[i].white,&moves->values[i].black};
        for(int k=0;k<2;k++){
            pgn_move_t *m=pair[k];
            if(m->notation[0])n++;
            if(tree && m->alternatives)
                for(size_t j=0;j<m->alternatives->length;j++)n+=walk(m->alternatives->values[j],1);
        }
    }
    return n;
}
int main(int argc,char**argv){
    FILE *f=fopen(argv[1],"rb");if(!f)return 1;
    if(fseek(f,0,SEEK_END))return 2;
    long size=ftell(f);if(size<0)return 2;rewind(f);
    char *input=malloc((size_t)size+1);if(!input)return 2;
    if(fread(input,1,size,f)!=(size_t)size)return 2;
    fclose(f);input[size]=0;
    uint64_t games=0,plies=0,all=0,fp=14695981039346656037ULL;
    size_t off=0;struct timespec t,z;clock_gettime(CLOCK_MONOTONIC,&t);
    while(off<(size_t)size){
        while(off<(size_t)size && isspace((unsigned char)input[off]))off++;
        if(off==(size_t)size)break;
        pgn_t *p=pgn_init();if(!p)return 3;
        size_t n=pgn_parse(p,input+off);
        if(!n||n>(size_t)size-off){pgn_cleanup(p);return 4;}
        uint64_t ml=walk(p->moves,0);all+=walk(p->moves,1);
        games++;plies+=ml;fp=(fp^ml)*1099511628211ULL;
        pgn_cleanup(p);off+=n;
    }
    clock_gettime(CLOCK_MONOTONIC,&z);
    uint64_t ns=(uint64_t)((z.tv_sec-t.tv_sec)*1000000000LL+z.tv_nsec-t.tv_nsec);
    printf("{\"games\":%"PRIu64",\"plies\":%"PRIu64",\"all_plies\":%"PRIu64",\"errors\":0,\"fingerprint\":%"PRIu64",\"ns\":%"PRIu64"}\n",games,plies,all,fp,ns);
    free(input);
}
