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
    assert (dest / "LICENSE").is_file()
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
}
''')
subprocess.run(["cargo","+1.97.1","run","--quiet","--release"],cwd=consumer,check=True)
tree = subprocess.check_output(["cargo","+1.97.1","tree","-d","--locked"],cwd=consumer,text=True)
assert not tree.strip(), tree
print(json.dumps(dict(version=version,revision=revision,archives=report,consumer="pass",duplicate_tree=tree)))
