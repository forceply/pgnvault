// Original benchmark-only adapter using documented public interfaces.
#include "chess.hpp"
#include <chrono>
#include <fstream>
#include <sstream>
#include <iostream>
#include <cstdint>
class Counter : public chess::pgn::Visitor {
public:
    uint64_t games=0,plies=0,n=0,errors=0,digest=14695981039346656037ull;
    bool legal;
    chess::Board board;
    explicit Counter(bool l):legal(l){}
    void startPgn() override {n=0;if(legal)board=chess::Board();}
    void header(std::string_view k,std::string_view) override {
        if(legal&&(k=="FEN"))throw std::runtime_error("unsupported setup");
    }
    void startMoves() override {}
    void move(std::string_view san,std::string_view) override {
        if(san.empty())return;
        ++n;
        if(legal){auto m=chess::uci::parseSan(board,san);board.makeMove(m);}
    }
    void endPgn() override {++games;plies+=n;digest=(digest^n)*1099511628211ull;}
};
int main(int argc,char**argv){
    std::ifstream f(argv[1],std::ios::binary);
    if(!f)return 1;
    std::string data((std::istreambuf_iterator<char>(f)),{});
    std::istringstream input(std::move(data));
    Counter v(std::string_view(argv[2])=="legal");
    auto t=std::chrono::steady_clock::now();
    chess::pgn::StreamParser parser(input);
    if(parser.readGames(v))return 2;
    auto ns=std::chrono::duration_cast<std::chrono::nanoseconds>(std::chrono::steady_clock::now()-t).count();
    std::cout<<"{\"games\":"<<v.games<<",\"plies\":"<<v.plies<<",\"errors\":"<<v.errors<<",\"fingerprint\":"<<v.digest<<",\"ns\":"<<ns<<"}\n";
}
