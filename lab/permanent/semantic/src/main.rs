// Original benchmark-only adapter; public GigaChess API.
use gigachess::{Board, Variant, fen::parse_fen_with_variant, san::san_to_move};
use std::io::{self, Write};
fn main() -> io::Result<()> {
    let args: Vec<_> = std::env::args().collect();
    let input = std::fs::read_to_string(&args[2])?;
    let mut out = io::BufWriter::new(io::stdout().lock());
    for line in input.lines() {
        let (mut board, san) = if args[1] == "fixture" {
            let mut fields = line.splitn(3, '\t');
            let variant = match fields.next().unwrap() {
                "standard" => Variant::Standard,
                "chess960" => Variant::Chess960,
                _ => panic!("unknown fixture variant"),
            };
            let board = parse_fen_with_variant(fields.next().unwrap(), variant).expect("FEN");
            (board, fields.next().unwrap())
        } else {
            (Board::startpos(), line)
        };
        for token in san.split_ascii_whitespace() {
            let mv = san_to_move(&board, token).expect("invalid SAN");
            assert!(!mv.is_null(), "null move excluded from this profile");
            board.make_move_unchecked(mv);
            if args[1] == "fixture" {
                write!(out, "{} ", mv.to_uci_string())?;
            } else {
                out.write_all(&mv.word().to_le_bytes())?;
            }
        }
        if args[1] == "fixture" {
            writeln!(out, "|{}", board.to_fen())?;
        } else {
            out.write_all(&0xffffu16.to_le_bytes())?;
        }
    }
    out.flush()
}
