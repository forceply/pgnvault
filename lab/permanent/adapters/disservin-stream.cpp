// Original benchmark adapter, public visitor interface only.
#include "chess.hpp"
#include <fstream>
#include <iostream>
#include <string_view>
#include <array>
#include <cstdint>

static void frame(std::string_view v) {
    auto n = static_cast<uint32_t>(v.size());
    for (unsigned i=0;i<4;i++) std::cout.put(static_cast<char>(n>>(8*i)));
    std::cout.write(v.data(),v.size());
}
class Visitor : public chess::pgn::Visitor {
    bool metadata;
    bool first=true;
public:
    explicit Visitor(bool m):metadata(m){}
    void startPgn() override { first=true; }
    void header(std::string_view key,std::string_view value) override {
        if(metadata && (key=="Event" || key=="White" || key=="Black" || key=="Result")) {
            std::cout.put('T');frame(key);frame(value);
        }
    }
    void startMoves() override { if(metadata) skipPgn(true); }
    void move(std::string_view san,std::string_view) override {
        if(metadata || san.empty()) return;
        if(!first) std::cout.put(' ');
        first=false;
        while(!san.empty() && (san.back()=='!' || san.back()=='?')) san.remove_suffix(1);
        std::cout.write(san.data(),san.size());
    }
    void endPgn() override {
        if(metadata) std::cout.put('E');
        else std::cout.put('\n');
    }
};
template<std::size_t N>
static int parse(std::istream& input, Visitor& visitor) {
    chess::pgn::StreamParser<N> parser(input);
    return parser.readGames(visitor) ? 2 : 0;
}
int main(int argc,char**argv) {
    if(argc!=3 && argc!=4) return 3;
    std::ios::sync_with_stdio(false);
    std::string_view mode=argv[1];
    if(mode!="headers" && mode!="san") return 3;
    std::ifstream file;
    std::istream* input=&std::cin;
    if(std::string_view(argv[2])!="-") {
        file.open(argv[2],std::ios::binary);
        if(!file) return 1;
        input=&file;
    }
    Visitor v(mode=="headers");
    int rc=0;
    if(argc==3) {
        chess::pgn::StreamParser parser(*input);
        rc=parser.readGames(v) ? 2 : 0;
    } else {
        std::string_view size=argv[3];
        if(size=="256") rc=parse<256>(*input,v);
        else if(size=="1024") rc=parse<1024>(*input,v);
        else if(size=="4096") rc=parse<4096>(*input,v);
        else return 3;
    }
    if(rc) return rc;
    std::cout.flush();
    return std::cout ? 0:4;
}
