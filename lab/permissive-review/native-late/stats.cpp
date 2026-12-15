// Original independent public API benchmark; no upstream implementation.
#include "pgnstats/parser.hpp"
#include <fstream>
#include <iostream>
#include <chrono>
#include <cstdint>
int main(int argc,char**argv){
 auto t=std::chrono::steady_clock::now();
 std::ifstream input(argv[1],std::ios::binary);if(!input)return 1;
 pgnstats::PgnParser parser(input);
 uint64_t games=0,plies=0,fp=14695981039346656037ull,comments=0,nags=0,variations=0;
 while(auto g=parser.next()){uint64_t n=g->moves.size();games++;plies+=n;fp=(fp^n)*1099511628211ull;comments+=g->comments;nags+=g->nags;variations+=g->variations;}
 auto ns=std::chrono::duration_cast<std::chrono::nanoseconds>(std::chrono::steady_clock::now()-t).count();
 std::cout<<"{\"games\":"<<games<<",\"plies\":"<<plies<<",\"fingerprint\":"<<fp<<",\"comments\":"<<comments<<",\"nags\":"<<nags<<",\"variations\":"<<variations<<",\"ns\":"<<ns<<"}\n";
}
