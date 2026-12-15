// Original benchmark-only adapter; public GigaChess API.
use gigachess::{Board, Variant, fen::parse_fen_with_variant, san::san_to_move};
use std::io::{self, Write};
fn main() -> io::Result<()> {
    let args: Vec<_> = std::env::args().collect();
    let input = std::fs::read_to_string(&args[2])?;
    let mut out = io::BufWriter::new(io::stdout().lock());
    let mode = args[1].as_str();
    for line in input.lines() {
        let (mut board, san) = if mode == "fixture" || mode == "tree-fen-fixture" {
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
        let mut previous = None;
        let mut stack = Vec::new();
        for token in san.split_ascii_whitespace() {
            if mode == "tree"
                || mode == "tree-fixture"
                || mode == "tree-fen-fixture"
                || mode == "tree-framed"
            {
                match token {
                    "(" => {
                        let prior: Board =
                            previous.take().expect("variation without previous move");
                        stack.push((board.clone(), prior.clone()));
                        board = prior;
                        if mode == "tree" {
                            out.write_all(&0xfffdu16.to_le_bytes())?;
                        } else if mode == "tree-framed" {
                            out.write_all(&[1])?;
                        } else {
                            writeln!(out, "open|{}", board.to_fen())?;
                        }
                        continue;
                    }
                    ")" => {
                        let (saved, prior) = stack.pop().expect("unbalanced variation");
                        board = saved;
                        previous = Some(prior);
                        if mode == "tree" {
                            out.write_all(&0xfffeu16.to_le_bytes())?;
                        } else if mode == "tree-framed" {
                            out.write_all(&[2])?;
                        } else {
                            writeln!(out, "close|{}", board.to_fen())?;
                        }
                        continue;
                    }
                    _ => {}
                }
                previous = Some(board.clone());
            }
            let mv = san_to_move(&board, token).expect("invalid SAN");
            assert!(
                !mv.is_null() || mode == "tree-framed",
                "null move excluded from this profile"
            );
            board.make_move_unchecked(mv);
            if mode == "tree-fixture" || mode == "tree-fen-fixture" {
                writeln!(out, "{}|{}", mv.to_uci_string(), board.to_fen())?;
            } else if args[1] == "fixture" {
                write!(out, "{} ", mv.to_uci_string())?;
            } else {
                if mode == "tree-framed" {
                    out.write_all(&[0])?;
                }
                out.write_all(&mv.word().to_le_bytes())?;
            }
        }
        assert!(stack.is_empty(), "unclosed variation");
        if mode == "tree-fixture" || mode == "tree-fen-fixture" {
            writeln!(out, "end|{}", board.to_fen())?;
        } else if args[1] == "fixture" {
            writeln!(out, "|{}", board.to_fen())?;
        } else if mode == "tree-framed" {
            out.write_all(&[3])?;
        } else {
            out.write_all(&0xffffu16.to_le_bytes())?;
        }
    }
    out.flush()
}
