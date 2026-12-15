// Original research-only public API observations.
#include "PgnParser.hpp"
#include <iostream>
#include <fstream>
#include <string>
#include <spdlog/spdlog.h>
int main(int argc,char**argv){
 spdlog::set_level(spdlog::level::off);
 PgnParser::GameIterator it(argv[1]);
 unsigned i=0;
 while(it.hasNext()){
   auto g=it.getNext();
   if(g.empty())continue;
   std::cout<<"GAME "<<++i<<" state="<<int(g.getCurrentState())<<" moves="<<g.moves.size()<<" positions="<<g.positions.size()<<"\n";
   for(auto s:g.moves)std::cout<<"TOKEN "<<s<<"\n";
 }
}
