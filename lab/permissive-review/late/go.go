package main
import ("fmt"; "os"; "time"; chess "github.com/corentings/chess/v2")
func main(){
 start:=time.Now()
 f,e:=os.Open(os.Args[1]);if e!=nil{panic(e)};defer f.Close()
 s:=chess.NewScanner(f); var games,plies uint64; fp:=uint64(14695981039346656037)
 for s.HasNext(){g,e:=s.ParseNext();if e!=nil{panic(e)};n:=uint64(len(g.Moves()));games++;plies+=n;fp=(fp^n)*1099511628211}
 fmt.Printf("{\"games\":%d,\"plies\":%d,\"fingerprint\":%d,\"ns\":%d}\n",games,plies,fp,time.Since(start).Nanoseconds())
}
