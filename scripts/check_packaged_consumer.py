#!/usr/bin/env python3
"""Nonpublishing clean-consumer check using only extracted native .crate archives."""
import hashlib
import json
import pathlib
import subprocess
import sys
import tarfile
import tomllib

package_dir = pathlib.Path(sys.argv[1]).resolve()
workspace = pathlib.Path(sys.argv[2]).resolve()
version = sys.argv[3]
revision = sys.argv[4]
workspace.mkdir(parents=True, exist_ok=True)
packages = ["pgnvault-core", "pgnvault-driver", "pgnvault"]
report = []
for name in packages:
    archive = package_dir / f"{name}-{version}.crate"
    with tarfile.open(archive, "r:gz") as tar:
        entries = tar.getnames()
        prefix = f"{name}-{version}/"
        assert all(x.startswith(prefix) or x == prefix.rstrip("/") for x in entries)
        assert not any("/target/" in x or "/node_modules/" in x or "/testkit/" in x for x in entries)
        tar.extractall(workspace, filter="data")
    dest = workspace / f"{name}-{version}"
    meta = json.loads((dest / ".cargo_vcs_info.json").read_text())
    assert meta["git"]["sha1"] == revision and not meta["git"].get("dirty")
    assert (dest / "LICENSE").is_file() and (dest / "THIRD_PARTY_NOTICES.md").is_file()
    notices=(dest / "THIRD_PARTY_NOTICES.md").read_text()
    assert 'gigachess =0.6.1' in notices and '5f9ff3718e0c56f3d515cf0902da08e223bf465470cbab7373160b65adad9e7f' in notices
    manifest = tomllib.loads((dest / "Cargo.toml").read_text())
    assert manifest["package"]["version"] == version
    report.append(dict(crate=name,sha256=hashlib.sha256(archive.read_bytes()).hexdigest(),entries=len(entries),vcs=meta["git"]["sha1"]))
consumer = workspace / "consumer"
(consumer / "src").mkdir(parents=True)
manifest = f"""[package]
name="pgnvault-release-consumer"
version="0.0.0"
edition="2024"
publish=false
[dependencies]
pgnvault={{ version="={version}", features=["driver"], path="../pgnvault-{version}" }}
pgnvault-core={{ version="={version}", path="../pgnvault-core-{version}" }}
pgnvault-driver={{ version="={version}", path="../pgnvault-driver-{version}" }}
chessdb={{ version="=0.5.0", default-features=false }}
[patch.crates-io]
pgnvault-core={{ path="../pgnvault-core-{version}" }}
pgnvault-driver={{ path="../pgnvault-driver-{version}" }}
"""
(consumer / "Cargo.toml").write_text(manifest)
(consumer / "src/main.rs").write_text(r'''
use chessdb::record::Cancel;
use pgnvault::{CanonicalWriterConfig, NullMovePolicy};
use pgnvault::driver::PgnInterchangeConfig;
fn main() {
    let mut games = Vec::new();
    let cancel = Cancel::default();
    let config = PgnInterchangeConfig::strict_canonical_interchange();
    pgnvault::driver::read_pgn_games_bytes(b"1. e4 -- (1... e5 2. Nf3) 2. Nf3 *", &config, &cancel, |g| {
        games.push(g); Ok(())
    }).unwrap();
    assert_eq!(games.len(), 1);
    let mut doc = Vec::new();
    let cfg: pgnvault_core::CanonicalWriterConfig = CanonicalWriterConfig::default();
    pgnvault_driver::write_pgn_game(&games[0], &mut doc, &cfg, NullMovePolicy::AllowAnalysis, &cancel).unwrap();
    assert!(std::str::from_utf8(&doc).unwrap().contains("--"));
    let mut reparsed = Vec::new();
    pgnvault::driver::read_pgn_games_bytes(&doc, &config, &cancel, |g| {
        reparsed.push(g); Ok(())
    }).unwrap();
    assert_eq!(games, reparsed);
    let mut typed = Vec::new();
    pgnvault_driver::read_pgn_games_bytes(b"[Result \"*\"]\n\n1. e4 ;literal }\ne5 *", &config, &cancel, |g| { typed.push(g); Ok(()) }).unwrap();
    let mut header = Vec::new();
    pgnvault_driver::write_pgn_header(&typed[0].header, &typed[0].start, &mut header, &cfg, &cancel).unwrap();
    let mut canon = Vec::new();
    pgnvault_driver::write_pgn_game(&typed[0], &mut canon, &cfg, NullMovePolicy::AllowAnalysis, &cancel).unwrap();
    assert!(canon.starts_with(&header));
    assert!(std::str::from_utf8(&canon).unwrap().contains(";literal }\n"));
    let mut reread = Vec::new();
    pgnvault_driver::read_pgn_games_bytes(&canon, &config, &cancel, |g| { reread.push(g); Ok(()) }).unwrap();
    assert_eq!(typed, reread);
    let mut tags = Vec::new();
    pgnvault_core::ChessBaseTagWriter::new(&mut tags).try_push_legacy_tag_checked("Event", r"path\to", b"\n").unwrap();
    assert!(std::str::from_utf8(&tags).unwrap().contains(r"path\to"));
}
''')
def run_consumer(path, toolchain):
    subprocess.run(["cargo",f"+{toolchain}","run","--quiet","--release"],cwd=path,check=True)
    duplicate = subprocess.check_output(["cargo",f"+{toolchain}","tree","-d","--locked"],cwd=path,text=True)
    assert not duplicate.strip(), duplicate
    tree = subprocess.check_output(["cargo",f"+{toolchain}","tree","--locked"],cwd=path,text=True)
    assert "gigachess v0.6.1" in tree and "gigachess v0.6.0" not in tree, tree
    return dict(toolchain=toolchain,duplicate_tree=duplicate,gigachess="0.6.1")
results = [run_consumer(consumer, "1.89.0"),run_consumer(consumer, "1.97.1")]
# Separately prove the core-only and default facade archive consumers at their
# declared MSRV. No driver dependency or testkit/checkout is available here.
for name in ('pgnvault-core','pgnvault'):
    c=workspace/f'consumer-{name}';(c/'src').mkdir(parents=True)
    (c/'Cargo.toml').write_text(f'''[package]
name="consumer-{name}"
version="0.0.0"
edition="2024"
publish=false
[dependencies]
{name}={{version="={version}",path="../{name}-{version}"}}
[patch.crates-io]
pgnvault-core={{path="../pgnvault-core-{version}"}}
pgnvault-driver={{path="../pgnvault-driver-{version}"}}
''')
    symbol=name.replace('-','_')
    (c/'src/main.rs').write_text(f'use {symbol}::{{ParseOptions, scan_partition}}; fn main() {{ let (p,r)=scan_partition(b"1. e4 *", &ParseOptions::default()); assert_eq!(p.records.len(),1); assert_eq!(r.error_records,0); }}')
    result=run_consumer(c,"1.88.0")
    tree=subprocess.check_output(["cargo","+1.88.0","tree","--locked"],cwd=c,text=True)
    assert "pgnvault-driver" not in tree and "chessdb" not in tree, tree
    result['consumer']=name;results.append(result)
print(json.dumps(dict(version=version,revision=revision,archives=report,consumer="pass",consumers=results)))
