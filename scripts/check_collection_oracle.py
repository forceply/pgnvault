"""Independent python-chess oracle, test only; no production dependency."""
import pathlib
import sys
import chess.pgn
root=pathlib.Path(sys.argv[1])
expected=[("First","*",["e2e4","e7e5","g1f3"]),("Second","1/2-1/2",["c2c4","e7e5","b1c3"]),("Third","*",["g1f3","d7d5"])]
for name,nl in (("lf.pgn",b"\n"),("crlf.pgn",b"\r\n")):
    path=root/name
    data=path.read_bytes()
    assert data.count(nl+nl+b"[Event")==2 and data.endswith(nl+nl)
    if name=="crlf.pgn":
        assert b"\n" not in data.replace(b"\r\n",b"")
    with path.open(encoding="utf-8") as f:
        got=[]
        while (game:=chess.pgn.read_game(f)) is not None:
            assert not game.errors, game.errors
            got.append((game.headers["Event"],game.headers["Result"],[m.uci() for m in game.mainline_moves()]))
            if len(got)==1:
                assert len(game.variations)==2 and game.variations[1].move.uci()=="d2d4"
                assert game.variations[1].variations[0].move.uci()=="d7d5"
        assert got==expected,got
    print(name, "3/3 independent complete records with exact ordered moves and variation")
