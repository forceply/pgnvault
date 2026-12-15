// Original independent predicate oracle. Only public Disservin board API.
// No CBVault query implementation or alternate production board.
#include "chess.hpp"
#include <array>
#include <fstream>
#include <iostream>
#include <sstream>
#include <string>
#include <vector>
using namespace chess;
int main(int argc,char**argv) {
    if(argc!=2) return 2;
    std::ifstream in(argv[1]); if(!in) return 2;
    std::string line,san;
    unsigned id=0;
    const std::array<const char*,5> names={"Q1-bh7","Q1-nf3-pe5-persist","Q2-queenless","Q2-white-doubled","Q2-queenless-and-nf3"};
    while(std::getline(in,line)) {
        ++id;
        Board b;
        std::array<bool,5> hit{};
        unsigned streak=0;
        bool nf3=false;
        auto observe=[&](unsigned number) {
            if(number<=40) {
                hit[0] |= b.at(Square("h7"))==Piece(PieceType::BISHOP,Color::WHITE);
                bool knight=b.at(Square("f3"))==Piece(PieceType::KNIGHT,Color::WHITE);
                bool pawn=b.at(Square("e5"))==Piece(PieceType::PAWN,Color::BLACK);
                streak=knight&&pawn?streak+1:0;
                hit[1] |= streak>=2;
                nf3 |= knight;
            }
            if(number<=999) {
                hit[2] |= b.pieces(PieceType::QUEEN).empty();
                for(int file=0;file<8;file++) {
                    unsigned pawns=0;
                    for(int rank=0;rank<8;rank++)
                        pawns+=b.at(Square(rank*8+file))==Piece(PieceType::PAWN,Color::WHITE);
                    hit[3] |= pawns>=2;
                }
            }
        };
        observe(1);
        std::istringstream tokens(line);
        while(tokens>>san) {
            auto number=b.fullMoveNumber();
            auto mv=uci::parseSan(b,san);
            b.makeMove(mv);
            observe(number);
        }
        hit[4]=hit[2]&&nf3;
        for(unsigned i=0;i<hit.size();i++) if(hit[i]) std::cout<<names[i]<<'\t'<<id<<'\n';
    }
    return in.eof() && std::cout ? 0:3;
}
