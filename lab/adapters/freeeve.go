// Benchmark-only API adapter. No external implementation source copied.
package main
import ("bytes";"encoding/json";"log";"os";"time";"github.com/freeeve/pgn/v3")
func main(){
 b,e:=os.ReadFile(os.Args[1]);if e!=nil{log.Fatal(e)}
 t:=time.Now();p:=pgn.GamesFromReader(bytes.NewReader(b),1)
 var games,plies uint64;var fp uint64=14695981039346656037
 for g:=range p.Games {n:=uint64(len(g.Moves));games++;plies+=n;fp=(fp^n)*1099511628211}
 if e:=p.Err();e!=nil{log.Fatal(e)}
 json.NewEncoder(os.Stdout).Encode(map[string]uint64{"games":games,"plies":plies,"errors":0,"fingerprint":fp,"ns":uint64(time.Since(t).Nanoseconds())})
}
