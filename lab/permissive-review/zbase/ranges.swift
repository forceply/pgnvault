// Original benchmark using unchanged upstream PGN APIs.
import Foundation
let start = DispatchTime.now().uptimeNanoseconds
let data = try Data(contentsOf: URL(fileURLWithPath: CommandLine.arguments[1]), options: .mappedIfSafe)
let ranges = PGN.gameRanges(data)
var hash: UInt64 = 14695981039346656037
var bytes = 0
for r in ranges { bytes += r.count; hash = (hash ^ UInt64(r.count)) &* 1099511628211 }
let elapsed = DispatchTime.now().uptimeNanoseconds - start
print("{\"games\":\(ranges.count),\"bytes\":\(bytes),\"fingerprint\":\(hash),\"ns\":\(elapsed)}")
