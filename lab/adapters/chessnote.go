// Benchmark-only API adapter, includes library's own multi-game splitting.
package main
import("os";"log";"time";"encoding/json";"github.com/YashBhalodi/chessnote")
func main(){
 b,e:=os.ReadFile(os.Args[1]);if e!=nil{log.Fatal(e)}
 data:=string(b);t:=time.Now()
 var games,plies uint64;var fp uint64=14695981039346656037
 for _,s:=range chessnote.SplitMultiGame(data){
  g,e:=chessnote.ParseString(s);if e!=nil{log.Fatal(e)}
  n:=uint64(len(g.Moves));games++;plies+=n;fp=(fp^n)*1099511628211
 }
 json.NewEncoder(os.Stdout).Encode(map[string]uint64{"games":games,"plies":plies,"errors":0,"fingerprint":fp,"ns":uint64(time.Since(t).Nanoseconds())})
}
