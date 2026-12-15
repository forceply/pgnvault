// Original benchmark adapter using the public visitor API.
#include "chess.hpp"
#include <chrono>
#include <fstream>
#include <iostream>
#include <cstdint>
class Counter : public chess::pgn::Visitor {
public:
 uint64_t games=0,plies=0,n=0,fp=14695981039346656037ull;
 void startPgn() override {n=0;}
 void header(std::string_view,std::string_view) override {}
 void startMoves() override {}
 void move(std::string_view san,std::string_view) override {if(!san.empty())++n;}
 void endPgn() override {++games;plies+=n;fp=(fp^n)*1099511628211ull;}
};
int main(int argc,char**argv){
 auto t=std::chrono::steady_clock::now();
 std::ifstream input(argv[1],std::ios::binary);if(!input)return 1;
 Counter v; chess::pgn::StreamParser parser(input);if(parser.readGames(v))return 2;
 auto ns=std::chrono::duration_cast<std::chrono::nanoseconds>(std::chrono::steady_clock::now()-t).count();
 std::cout<<"{\"games\":"<<v.games<<",\"plies\":"<<v.plies<<",\"fingerprint\":"<<v.fp<<",\"ns\":"<<ns<<"}\n";
}
