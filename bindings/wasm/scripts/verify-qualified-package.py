"""Validate exact hosted npm archive and qualified browser receipt before publication."""
import base64
import hashlib
import json
import pathlib
import sys
import tarfile

root = pathlib.Path(sys.argv[1]); version, sha = sys.argv[2:4]
file = root / f"pgnvault-{version}.tgz"
if (root / "candidate-sha.txt").read_text().strip() != sha:
    raise SystemExit("qualification artifact candidate SHA mismatch")
if sorted(root.glob("*.tgz")) != [file]:
    raise SystemExit("unexpected npm archive count or version")
data = file.read_bytes()
if len(data) > 16 * 1024 * 1024:
    raise SystemExit("npm archive exceeds release admission size cap")
sha256 = hashlib.sha256(data).hexdigest()
if (root / "SHA256SUMS").read_text().strip() != f"{sha256}  {file.name}":
    raise SystemExit("qualification archive checksum mismatch")
pack = json.loads((root / "npm-pack.json").read_text())[0]
sri = "sha512-" + base64.b64encode(hashlib.sha512(data).digest()).decode()
if pack["integrity"] != sri or pack["shasum"] != hashlib.sha1(data).hexdigest():
    raise SystemExit("npm pack integrity mismatch")
with tarfile.open(file, "r:gz") as tar:
    files = tar.getnames()
    if any(not m.isfile() or not m.name.startswith("package/") or ".." in pathlib.PurePosixPath(m.name).parts for m in tar.getmembers()):
        raise SystemExit("unexpected archive entry")
    allowed = {"package/package.json", "package/LICENSE", "package/README.md", "package/THIRD_PARTY_NOTICES.md"}
    if any(n not in allowed and not n.startswith(("package/pkg/", "package/licenses/")) for n in files):
        raise SystemExit("unexpected archive content")
    manifest = json.load(tar.extractfile("package/package.json"))
    if manifest["name"] != "pgnvault" or manifest["version"] != version or manifest["private"] is not False or manifest["license"] != "MIT":
        raise SystemExit("invalid npm package metadata")
    wasm = tar.extractfile("package/pkg/pgnvault_wasm_bg.wasm").read()
    for name in ("LICENSE", "THIRD_PARTY_NOTICES.md", "pkg/index.d.ts", "pkg/core.js", "pkg/web.js", "pkg/node.js"):
        if "package/" + name not in files:
            raise SystemExit(f"required package file missing: {name}")
rows = []
for line in (root / "browser-tests.txt").read_text().splitlines():
    try:
        rows.append(json.loads(line))
    except ValueError:
        pass
for host in ("chromium", "webkit"):
    if not any(row.get("host") == host and row.get("native_parity") is True and row.get("one_local_wasm_request") is True and row.get("offline_after_init") is True for row in rows):
        raise SystemExit(f"packed browser gate missing: {host}")
if "packed Node consumer pass" not in (root / "browser-tests.txt").read_text():
    raise SystemExit("packed Node gate missing")
print(json.dumps({"version": version, "native_version": manifest.get("nativeVersion", version), "candidate_sha": sha, "npm_integrity": sri, "npm_sha256": sha256, "wasm_sha256": hashlib.sha256(wasm).hexdigest(), "archive_bytes": len(data), "browser_gates": ["chromium", "webkit"], "entry_count": len(files)}, indent=2))
