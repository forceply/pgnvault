import Foundation
import ChessCore
let start = DispatchTime.now().uptimeNanoseconds
let data = try String(contentsOfFile: CommandLine.arguments[1], encoding: .utf8)
let result = PGNParser.parseCounted(data)
var plies: UInt64 = 0
var fp: UInt64 = 14695981039346656037
for game in result.games {
    let n = UInt64(game.moves.count)
    plies += n
    fp = (fp ^ n) &* 1099511628211
}
let ns = DispatchTime.now().uptimeNanoseconds - start
print("{\"games\":\(result.games.count),\"plies\":\(plies),\"fingerprint\":\(fp),\"ns\":\(ns),\"skipped\":\(result.oversizedRecordsSkipped)}")
