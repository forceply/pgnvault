// MIT lab adapter using the pinned library's public GameIterator interface.
// This profile includes streaming file reads and owned board snapshots.
#include "PgnParser.hpp"
#include <chrono>
#include <cstdint>
#include <iostream>
int main(int argc,char**argv){
    uint64_t games=0,plies=0,errors=0,fp=14695981039346656037ULL;
    const auto t=std::chrono::steady_clock::now();
    PgnParser::GameIterator it(argv[1]);
    while(it.hasNext()){
        auto game=it.getNext();
        if(game.getCurrentState()==PgnParser::Game::ParseState::ERROR){++errors;continue;}
        if(game.empty())continue;
        auto n=game.moves.size();
        ++games;plies+=n;fp=(fp^n)*1099511628211ULL;
    }
    auto ns=std::chrono::duration_cast<std::chrono::nanoseconds>(std::chrono::steady_clock::now()-t).count();
    std::cout<<"{\"games\":"<<games<<",\"plies\":"<<plies<<",\"errors\":"<<errors<<",\"fingerprint\":"<<fp<<",\"ns\":"<<ns<<"}\n";
}
