// Benchmark-only adapter using public C API. Fixed-size limits disclosed.
#define _POSIX_C_SOURCE 200809L
#include <pgn/pgn.h>
#include <stdio.h>
#include <stdint.h>
#include <stdlib.h>
#include <time.h>
#include <inttypes.h>
int main(int argc,char **argv) {
    FILE *f=fopen(argv[1],"rb");if(!f)return 1;
    fseek(f,0,SEEK_END);long len=ftell(f);rewind(f);
    char *b=malloc((size_t)len+1);if(!b)return 1;
    if(fread(b,1,len,f)!=(size_t)len)return 1;
    fclose(f);b[len]=0;
    const char *cursor=b;
    pgnTag tags[256];pgnMove moves[4096];
    uint64_t games=0,plies=0,fp=14695981039346656037ULL;
    struct timespec a,z;clock_gettime(CLOCK_MONOTONIC,&a);
    while(*cursor){
        uintptr_t nt=256,nm=4096;
        const char *before=cursor;
        if(pgnTags(&cursor,tags,&nt)||pgnMoves(&cursor,moves,&nm))return 2;
        if(!nt&&!nm)break;
        if(cursor<=before)return 3;
        games++;plies+=nm;fp=(fp^nm)*1099511628211ULL;
    }
    clock_gettime(CLOCK_MONOTONIC,&z);
    uint64_t ns=(uint64_t)((z.tv_sec-a.tv_sec)*1000000000LL+z.tv_nsec-a.tv_nsec);
    printf("{\"games\":%"PRIu64",\"plies\":%"PRIu64",\"errors\":0,\"fingerprint\":%"PRIu64",\"ns\":%"PRIu64"}\n",games,plies,fp,ns);
    free(b);
}
