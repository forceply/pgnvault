"""Small correctness probe against an exact CBVault release object.
No external corpora, copying into Git, or performance conclusions.
Generated expected ranges are from independently assembled game bytes."""
import argparse, hashlib, json, pathlib, subprocess, tempfile
REV="1833ee88e2c6ceab53e8ad470e2fe2abadc0e4a9"
PATH="crates/cbvault/src/pgn/split.rs"
A=b'[Event "A"]\n[Result "*"]\n\n1. e4 e5 *'
B=b'[Event "B"]\n[Result "*"]\n\n1. d4 d5 *'
def corpus():
    def pair(name,a,b,sep=b"\n\n",prefix=b"",suffix=b"\n"):
        data=prefix+a+sep+b+suffix
        start=len(prefix); second=start+len(a)+len(sep)
        return name,data,[[start,start+len(a)],[second,second+len(b)]]
    return [
        pair("ordinary",A,B),
        pair("crlf",A.replace(b"\n",b"\r\n"),B.replace(b"\n",b"\r\n"),b"\r\n\r\n",suffix=b"\r\n"),
        pair("brace_in_tag",A.replace(b'"A"',b'"A {"'),B),
        pair("semicolon_comment",A.replace(b"e5 *",b"e5 ; { not a brace comment\n*"),B),
        pair("percent_escape_in_movetext",A.replace(b"e5 *",b"e5\n% { ignored escape line\n*"),B),
        pair("blank_inside_comment",A.replace(b"e5 *",b'e5 { first\n\n[Event "fake"]\nlast } *'),B),
        pair("rav_and_nag",A.replace(b"e5 *",b"e5 $1 (1... c5 (1... e6)) *"),B),
        pair("tagless",b"1. e4 e5 *",b"1. d4 d5 *"),
        pair("adjacent_tagged",A,B,b"\n"),
        pair("escaped_tag",A.replace(b'"A"',b'"A \\"quoted\\" \\\\ path"'),B),
        pair("leading_trailing_space",A,B,prefix=b"\n\t\n",suffix=b" \n\t\n"),
        ("single_no_final_newline",A,[[0,len(A)]]),
        ("empty",b"",[]),
        ("whitespace",b" \n\t\r\n",[]),
    ]
RUST=r'''
#![allow(dead_code)]
#[path = "split.rs"] mod split;
fn main() {
    for path in std::env::args_os().skip(1) {
        let b=std::fs::read(path).unwrap();
        let result=std::panic::catch_unwind(||split::split_game_ranges(&b));
        match result {
            Ok(ranges) => {
                for (i,r) in ranges.iter().enumerate() {
                    if i!=0 {print!(",");}
                    print!("[{},{}]",r.start,r.end);
                }
                println!();
            }
            Err(_) => println!("PANIC"),
        }
    }
}
'''
def main():
    p=argparse.ArgumentParser()
    p.add_argument("--cbvault",required=True,type=pathlib.Path)
    p.add_argument("--output",required=True,type=pathlib.Path)
    a=p.parse_args()
    blob=subprocess.check_output(["git","-C",str(a.cbvault),"show",REV+":"+PATH])
    compiler=subprocess.check_output(["rustc","--version"],text=True).strip()
    with tempfile.TemporaryDirectory(prefix="pgnvault-structural-") as td:
        d=pathlib.Path(td);(d/"split.rs").write_bytes(blob);(d/"probe.rs").write_text(RUST)
        exe=d/"probe"
        subprocess.run(["rustc","--edition=2024","-O",str(d/"probe.rs"),"-o",str(exe)],check=True)
        rows=[];paths=[]
        for name,b,expected in corpus():
            f=d/(name+".pgn");f.write_bytes(b);paths.append(str(f))
            rows.append(dict(case=name,sha256=hashlib.sha256(b).hexdigest(),size=len(b),expected=expected))
        result=subprocess.run([str(exe),*paths],check=True,capture_output=True,text=True)
        lines=result.stdout.splitlines();assert len(lines)==len(rows)
        for row,line in zip(rows,lines):
            row["actual"]="PANIC" if line=="PANIC" else json.loads("["+line+"]")
            row["matches"]=row["expected"]==row["actual"]
    a.output.write_text(json.dumps(dict(revision=REV,source_path=PATH,source_sha256=hashlib.sha256(blob).hexdigest(),compiler=compiler,scope="synthetic structural correctness probe; not performance or full conformance",cases=rows),indent=2)+"\n")
    for row in rows: print(row["case"],"PASS" if row["matches"] else "DIFF",row["expected"],row["actual"])
    print("matched",sum(x["matches"] for x in rows),"of",len(rows))
if __name__=="__main__":main()
