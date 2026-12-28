"""Validate all native release archives against crates.io and the exact git version tag."""
import hashlib
import io
import json
import subprocess
import sys
import tarfile
import urllib.request

version = sys.argv[1]
tag = subprocess.check_output(["git", "rev-list", "-n1", "v" + version], text=True).strip()
if subprocess.run(["git", "merge-base", "--is-ancestor", tag, "HEAD"], check=False).returncode:
    raise SystemExit("native release tag not an ancestor of npm candidate")
subprocess.run(["git", "diff", "--exit-code", tag, "HEAD", "--", "crates/pgnvault-core", "crates/pgnvault-driver", "Cargo.toml", "Cargo.lock"], check=True)
receipt = {}
for name in ("pgnvault-core", "pgnvault-driver", "pgnvault"):
    with urllib.request.urlopen(f"https://index.crates.io/pg/nv/{name}", timeout=30) as r:
        records = [json.loads(line) for line in r.read().splitlines()]
    record = next((r for r in records if r["vers"] == version), None)
    if record is None or record["yanked"]:
        raise SystemExit(f"native registry release unavailable or yanked: {name} {version}")
    with urllib.request.urlopen(f"https://static.crates.io/crates/{name}/{name}-{version}.crate", timeout=30) as r:
        data = r.read(16 * 1024 * 1024 + 1)
    if len(data) > 16 * 1024 * 1024 or hashlib.sha256(data).hexdigest() != record["cksum"]:
        raise SystemExit(f"native checksum mismatch: {name}")
    with tarfile.open(fileobj=io.BytesIO(data), mode="r:gz") as archive:
        meta = json.load(archive.extractfile(f"{name}-{version}/.cargo_vcs_info.json"))
        if meta["git"]["sha1"] != tag or meta["git"].get("dirty", False):
            raise SystemExit(f"native archive was not built from the clean release tag: {name}")
    receipt[name] = {"version": version, "sha256": record["cksum"], "git_sha": tag}
print(json.dumps(receipt, indent=2))
