// Original public/internal API adapter compiled with unchanged upstream metadata classes.
using System.Diagnostics;
using System.Security.Cryptography;
using System.Text;
using System.Text.Json;
using VafraChessDB;
var watch=Stopwatch.StartNew();
using var input=File.OpenRead(args[0]);
using var hash=IncrementalHash.CreateHash(HashAlgorithmName.SHA256);
ulong games=0,tags=0,bytes=0,fallback=0,fp=14695981039346656037UL;
foreach(var g in PgnParser.ReadGames(input)){
 var raw=Encoding.UTF8.GetBytes(g.RawPgn);
 hash.AppendData(raw);
 games++;tags+=(ulong)g.Tags.Count;bytes+=(ulong)raw.Length;fallback+=g.UsedEncodingFallback?1UL:0UL;
 fp=unchecked((fp^(ulong)raw.Length)*1099511628211UL);
}
Console.WriteLine(JsonSerializer.Serialize(new {games,tags,bytes,fallback,fingerprint=fp,sha256=Convert.ToHexString(hash.GetHashAndReset()).ToLowerInvariant(),ns=(long)(watch.Elapsed.TotalMilliseconds*1000000)}));
