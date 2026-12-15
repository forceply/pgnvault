// Research-only adapter using public lexical API. No parser implementation.
package main
import ("encoding/json"; "fmt"; "io"; "os"; "time"; chess "github.com/corentings/chess/v2")
func main(){
 start:=time.Now()
 f,e:=os.Open(os.Args[1]);if e!=nil{panic(e)};defer f.Close()
 s:=chess.NewScanner(f,chess.WithScannerBufferSize(16*1024*1024))
 hist:=map[string]uint64{}; var games,plies,all,errors,undefined,tokens,unbalanced uint64; fp:=uint64(14695981039346656037)
 for {
  g,e:=s.ScanGame(); if e==io.EOF{break}; if e!=nil{fmt.Fprintln(os.Stderr,e);os.Exit(2)}
  ts,e:=chess.TokenizeGame(g);if e!=nil{panic(e)}
  depth:=0;var n uint64
  for _,t:=range ts{
   tokens++;if t.Error!=nil{errors++};if t.Type==chess.Undefined{undefined++;hist[fmt.Sprintf("%x",[]byte(t.Value))]++}
   switch t.Type{
   case chess.VariationStart:depth++
   case chess.VariationEnd:depth--;if depth<0{unbalanced++}
   case chess.SQUARE,chess.KingsideCastle,chess.QueensideCastle:all++;if depth==0{n++}
   }
  }
  if depth!=0{unbalanced++}
  games++;plies+=n;fp=(fp^n)*1099511628211
 }
 json.NewEncoder(os.Stdout).Encode(map[string]any{"undefined_hex_histogram":hist,"games":games,"plies":plies,"all_plies":all,"fingerprint":fp,"errors":errors,"undefined":undefined,"unbalanced":unbalanced,"tokens":tokens,"ns":uint64(time.Since(start).Nanoseconds())})
}
