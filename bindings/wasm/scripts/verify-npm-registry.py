"""Verify npm metadata and actual downloaded content against the admitted artifact."""
import base64
import hashlib
import json
import pathlib
import sys
import time
import urllib.error
import urllib.request

artifact = pathlib.Path(sys.argv[1]); version = sys.argv[2]
data = artifact.read_bytes()
sri = "sha512-" + base64.b64encode(hashlib.sha512(data).digest()).decode()
url = "https://registry.npmjs.org/pgnvault/" + version
for attempt in range(20):
    try:
        with urllib.request.urlopen(url, timeout=20) as r:
            info = json.load(r)
        break
    except urllib.error.HTTPError as e:
        if e.code != 404 or attempt == 19:
            raise
        time.sleep(3)
else:
    raise SystemExit("npm registry version did not appear")
if info["name"] != "pgnvault" or info["version"] != version or info["dist"]["integrity"] != sri or info["dist"]["shasum"] != hashlib.sha1(data).hexdigest():
    raise SystemExit("npm registry metadata differs from qualified package")
expected_url = f"https://registry.npmjs.org/pgnvault/-/pgnvault-{version}.tgz"
if info["dist"]["tarball"] != expected_url:
    raise SystemExit("unexpected registry archive URL")
with urllib.request.urlopen(expected_url, timeout=30) as r:
    published = r.read(len(data) + 1)
if published != data:
    raise SystemExit("npm registry archive differs from qualified package")
print(json.dumps({"version":version,"integrity":sri,"sha256":hashlib.sha256(data).hexdigest(),"tarball":expected_url,"bytes":len(data)},indent=2))
