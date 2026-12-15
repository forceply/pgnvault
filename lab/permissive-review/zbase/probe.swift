// Original synthetic semantic round-trip observations; not a conformance oracle.
import Foundation
let fixtures: [(String,String)] = [
 ("ordinary","1. e4 e5 2. Nf3 Nc6 *"),
 ("nested","1. e4 (1. d4 d5 (1... Nf6)) e5 2. Nf3 *"),
 ("annotations","1. e4 $1 {hello} e5 {[%clk 0:01:00]} 2. Nf3 *"),
 ("duplicate-branches","1. e4 (1. e4 c5) e5 *"),
 ("semicolon","1. e4 ; first comment\ne5 *"),
 ("tagless","1. e4 e5 *"),
 ("arrows","1. e4 {[%cal Ge2e4] [%csl Ge4] note} e5 *")
]
func snapshot(_ g: Game) -> [String] {
 var rows = g.header.tags.map { "tag|"+$0.0+"|"+$0.1 }
 func walk(_ n: MoveNode, _ path:String) {
  rows.append(path+"|"+n.san+"|"+n.position.fen+"|"+n.commentBefore+"|"+n.commentAfter+"|"+n.nags.map(String.init).joined(separator:",")+"|"+n.arrows.map{ $0.color.pgnLetter+$0.from.name+$0.to.name }.joined(separator:",")+"|"+n.squares.map{ $0.color.pgnLetter+$0.square.name }.joined(separator:","))
  for (i,c) in n.children.enumerated(){walk(c,path+"."+String(i))}
 }
 walk(g.root,"root"); return rows
}
var observations:[[String:Any]] = []
for (name,body) in fixtures {
 let pgn = name == "tagless" ? body : "[Event \"Synthetic\"]\n[Result \"*\"]\n\n"+body
 do {
  let g=try PGN.parseGame(pgn)
  let written=PGN.write(g)
  let second=try PGN.parseGame(written)
  observations.append(["case":name,"snapshot_before":snapshot(g),"snapshot_after":snapshot(second),"written":written,"self_roundtrip":snapshot(g)==snapshot(second)])
 } catch { observations.append(["case":name,"error":String(describing:error)]) }
}
let output=try JSONSerialization.data(withJSONObject:observations, options:[.prettyPrinted,.sortedKeys])
print(String(decoding:output,as:UTF8.self))
