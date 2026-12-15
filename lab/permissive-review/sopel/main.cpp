// Original benchmark of upstream public API, no implementation copied.
#include "chess/Pgn.h"
#include <chrono>
#include <iostream>
#include <cstdint>
#include <windows.h>
#include <psapi.h>
int main(int argc,char**argv){
 auto t=std::chrono::steady_clock::now();
 pgn::LazyPgnFileReader reader(argv[1],16ull*1024*1024);
 if(!reader.isOpen())return 1;
 uint64_t games=0,plies=0,fp=14695981039346656037ull;
 for(const auto& g:reader){uint64_t n=0;for(auto san:g.moves()){if(!san.empty())++n;}games++;plies+=n;fp=(fp^n)*1099511628211ull;}
 auto ns=std::chrono::duration_cast<std::chrono::nanoseconds>(std::chrono::steady_clock::now()-t).count();
 PROCESS_MEMORY_COUNTERS counters{}; GetProcessMemoryInfo(GetCurrentProcess(),&counters,sizeof(counters));
 std::cout<<"{\"games\":"<<games<<",\"plies\":"<<plies<<",\"fingerprint\":"<<fp<<",\"ns\":"<<ns<<",\"peak_rss_kib\":"<<counters.PeakWorkingSetSize/1024<<"}\n";
}
