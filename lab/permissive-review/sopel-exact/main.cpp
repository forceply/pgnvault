// Original benchmark adapter, count and exact mainline SAN payload fingerprint.
#include "chess/Pgn.h"
#include <chrono>
#include <iostream>
#include <cstdint>
int main(int argc,char**argv){
 auto t=std::chrono::steady_clock::now();
 pgn::LazyPgnFileReader reader(argv[1],16ull*1024*1024);
 if(!reader.isOpen())return 1;
 uint64_t games=0,plies=0,fp=14695981039346656037ull,payload=14695981039346656037ull;
 for(const auto& g:reader){
  uint64_t n=0;
  for(auto san:g.moves()){if(san.empty())continue;++n;for(unsigned char c:san)payload=(payload^c)*1099511628211ull;payload=(payload^0)*1099511628211ull;}
  games++;plies+=n;fp=(fp^n)*1099511628211ull;payload=(payload^255)*1099511628211ull;
 }
 auto ns=std::chrono::duration_cast<std::chrono::nanoseconds>(std::chrono::steady_clock::now()-t).count();
 std::cout<<"{\"games\":"<<games<<",\"plies\":"<<plies<<",\"fingerprint\":"<<fp<<",\"payload\":"<<payload<<",\"ns\":"<<ns<<"}\n";
}
