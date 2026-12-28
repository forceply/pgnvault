#!/usr/bin/env python3
"""Deterministic non-publishing release rehearsal for PgnVault."""

from __future__ import annotations

import argparse
import hashlib
import json
import re
import shutil
import subprocess
import sys
import tarfile
import tempfile
import tomllib
from pathlib import Path

EXPECTED_ORDER = ["pgnvault-core", "pgnvault-driver", "pgnvault"]
PRIVATE_CRATES = {"pgnvault-testkit"}
FORBIDDEN_DEPS = {"chesscore", "shakmaty", "pgn-reader", "shakmaty-pgn", "disservin"}


def sha256_file(path: Path) -> str:
    h = hashlib.sha256()
    with path.open("rb") as f:
        for chunk in iter(lambda: f.read(65536), b""):
            h.update(chunk)
    return h.hexdigest()


def validate_tag_version(ref_name: str, expected_version: str) -> str:
    m = re.fullmatch(r"refs/tags/v([0-9]+\.[0-9]+\.[0-9]+(?:-[0-9A-Za-z.-]+)?)", ref_name)
    if not m:
        raise ValueError(f"Ref {ref_name!r} is not a valid stable version tag refs/tags/vX.Y.Z")
    tag_ver = m.group(1)
    if tag_ver != expected_version:
        raise ValueError(f"Tag version {tag_ver!r} does not match manifest version {expected_version!r}")
    return tag_ver


def inspect_workspace(repo_root: Path, expected_version: str) -> dict[str, dict[str, object]]:
    meta = json.loads(
        subprocess.check_output(
            ["cargo", "metadata", "--locked", "--no-deps", "--format-version", "1"],
            cwd=repo_root,
            text=True,
        )
    )
    packages = {p["name"]: p for p in meta["packages"]}
    for name in EXPECTED_ORDER:
        if name not in packages:
            raise RuntimeError(f"Missing required publishable crate {name!r}")
        pkg = packages[name]
        if pkg["version"] != expected_version:
            raise RuntimeError(f"{name} version {pkg['version']} != expected {expected_version}")
        if pkg["publish"] == []:
            raise RuntimeError(f"{name} is marked publish=false")
        for dep in pkg["dependencies"]:
            if dep["name"] in FORBIDDEN_DEPS:
                raise RuntimeError(f"{name} has forbidden comparator/external dependency {dep['name']}")
            if dep.get("path") and dep["name"] in PRIVATE_CRATES:
                raise RuntimeError(f"{name} depends on private crate {dep['name']}")
    for priv in PRIVATE_CRATES:
        if priv in packages and packages[priv]["publish"] != []:
            raise RuntimeError(f"Private crate {priv} must have publish = false")

    for crate in EXPECTED_ORDER:
        manifest = repo_root / "crates" / crate / "Cargo.toml"
        data = tomllib.loads(manifest.read_text())
        deps = data.get("dependencies", {})
        for req_internal in EXPECTED_ORDER:
            if req_internal == crate:
                continue
            if crate == "pgnvault-core" and req_internal in {"pgnvault-driver", "pgnvault"}:
                continue
            if crate == "pgnvault-driver" and req_internal == "pgnvault":
                continue
            if req_internal in deps:
                spec = deps[req_internal]
                ver = spec.get("version") if isinstance(spec, dict) else None
                if not spec.get("workspace") and ver not in {f"={expected_version}", expected_version}:
                    raise RuntimeError(f"{crate} pin for {req_internal} is {ver!r}, expected workspace or '={expected_version}'")

    order: list[str] = []
    remaining = list(EXPECTED_ORDER)
    while remaining:
        progressed = False
        for name in list(remaining):
            pkg = packages[name]
            internal_normal_deps = {
                d["name"]
                for d in pkg["dependencies"]
                if d["name"] in EXPECTED_ORDER and d["kind"] is None
            }
            if internal_normal_deps.issubset(set(order)):
                order.append(name)
                remaining.remove(name)
                progressed = True
        if not progressed:
            raise RuntimeError(f"Cycle/unresolved internal deps in {remaining}")
    if order != EXPECTED_ORDER:
        raise RuntimeError(f"Resolved publish order {order} != expected {EXPECTED_ORDER}")
    return packages


def verify_tarball_notices(crate_path: Path, crate_name: str, expected_sha: str) -> dict[str, object]:
    actual_sha = sha256_file(crate_path)
    with tarfile.open(crate_path, "r:gz") as tf:
        members = tf.getmembers()
        names = {m.name for m in members}
        prefix = f"{crate_name}-"
        vcs_member = next((m for m in members if m.name.endswith("/.cargo_vcs_info.json")), None)
        vcs_sha = None
        if vcs_member:
            f = tf.extractfile(vcs_member)
            if f:
                vcs_sha = json.loads(f.read().decode()).get("git", {}).get("sha1")
        has_chessdb_notice = any("ChessDB-NOTICE.txt" in n for n in names)
        has_cbvault_notice = any("CBVault-MIT.txt" in n for n in names)
        has_oschess_notice = any("oschess-cb-bridge-MIT.txt" in n for n in names)
        if not has_cbvault_notice or not has_oschess_notice:
            raise RuntimeError(f"{crate_name} tarball missing CBVault-MIT.txt or oschess-cb-bridge-MIT.txt")
        if crate_name == "pgnvault-core" and has_chessdb_notice:
            raise RuntimeError("pgnvault-core tarball must NOT contain ChessDB-NOTICE.txt")
        if crate_name in {"pgnvault-driver", "pgnvault"} and not has_chessdb_notice:
            raise RuntimeError(f"{crate_name} tarball must contain ChessDB-NOTICE.txt")
        notices_member = next((m for m in members if m.name.endswith("/THIRD_PARTY_NOTICES.md")), None)
        if crate_name == "pgnvault-core" and notices_member:
            txt = tf.extractfile(notices_member).read().decode(errors="replace")
            if "ChessDB-NOTICE" in txt:
                raise RuntimeError("pgnvault-core THIRD_PARTY_NOTICES.md references ChessDB-NOTICE")
    return {
        "crate": crate_name,
        "file": str(crate_path),
        "bytes": crate_path.stat().st_size,
        "sha256": actual_sha,
        "vcs_sha1": vcs_sha,
        "expected_sha_match": (expected_sha == actual_sha) if expected_sha else None,
        "entries": len(members),
        "has_chessdb_notice": has_chessdb_notice,
        "prefix_ok": any(m.name.startswith(prefix) for m in members),
    }


def simulate_publish_plan(
    order: list[str],
    version: str,
    tarballs: dict[str, Path],
    mock_existing: dict[str, str],
    fail_on_mismatch: bool,
) -> list[dict[str, object]]:
    plan: list[dict[str, object]] = []
    for crate in order:
        tp = tarballs[crate]
        local_sha = sha256_file(tp)
        remote_sha = mock_existing.get(crate)
        if remote_sha is not None:
            if remote_sha == local_sha:
                plan.append({"crate": crate, "version": version, "action": "skip_verified", "sha256": local_sha})
                continue
            if fail_on_mismatch:
                raise RuntimeError(f"Checksum mismatch for existing {crate} {version}: remote={remote_sha} local={local_sha}")
            plan.append({"crate": crate, "version": version, "action": "mismatch_detected", "sha256": local_sha})
            continue
        plan.append({"crate": crate, "version": version, "action": "publish_dry_run_only", "sha256": local_sha})
    return plan


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--repo-root", type=Path, default=Path("."))
    parser.add_argument("--version")
    parser.add_argument("--ref-name")
    parser.add_argument("--package-dir", type=Path, default=None)
    parser.add_argument("--skip-package", action="store_true")
    parser.add_argument("--expected-sha-map", type=Path, default=None)
    parser.add_argument("--simulate-existing-json", type=Path, default=None)
    parser.add_argument("--report", type=Path, required=True)
    args = parser.parse_args()

    repo_root = args.repo_root.resolve()
    args.version = args.version or tomllib.loads((repo_root / "Cargo.toml").read_text())["workspace"]["package"]["version"]
    args.ref_name = args.ref_name or f"refs/tags/v{args.version}"
    validate_tag_version(args.ref_name, args.version)
    packages = inspect_workspace(repo_root, args.version)

    expected_shas: dict[str, str] = {}
    if args.expected_sha_map and args.expected_sha_map.exists():
        expected_shas = json.loads(args.expected_sha_map.read_text())

    if args.package_dir:
        pkg_dir = args.package_dir.resolve()
    else:
        pkg_dir = Path(tempfile.mkdtemp(prefix="pgnvault-rehearse-pkg-"))

    if not args.skip_package:
        pkg_dir.mkdir(parents=True, exist_ok=True)
        # Cargo 1.97.1 can stage all unpublished workspace dependencies in a
        # temporary local registry. Keep MSRV checks separate from packaging.
        subprocess.check_call(
            ["cargo", "+1.97.1", "package", "--workspace", "--exclude",
             "pgnvault-testkit", "--locked", "--no-verify", "--target-dir",
             str(pkg_dir / "target")],
            cwd=repo_root,
        )
        for f in (pkg_dir / "target" / "package").glob("*.crate"):
            shutil.copy2(f, pkg_dir / f.name)

    tarball_paths: dict[str, Path] = {}
    inspections: list[dict[str, object]] = []
    for crate in EXPECTED_ORDER:
        candidate = pkg_dir / f"{crate}-{args.version}.crate"
        if not candidate.exists():
            alt = pkg_dir / "package" / f"{crate}-{args.version}.crate"
            if alt.exists():
                candidate = alt
            else:
                raise FileNotFoundError(f"Missing packaged tarball for {crate} {args.version} in {pkg_dir}")
        tarball_paths[crate] = candidate
        inspections.append(verify_tarball_notices(candidate, crate, expected_shas.get(crate, "")))

    for priv in PRIVATE_CRATES:
        if (pkg_dir / f"{priv}-{args.version}.crate").exists():
            raise RuntimeError(f"Private crate {priv} must not be in publishable artifacts")

    mock_existing: dict[str, str] = {}
    if args.simulate_existing_json:
        mock_existing = json.loads(args.simulate_existing_json.read_text())
    plan = simulate_publish_plan(EXPECTED_ORDER, args.version, tarball_paths, mock_existing, fail_on_mismatch=True)

    head_sha = subprocess.check_output(["git", "rev-parse", "HEAD"], cwd=repo_root, text=True).strip()
    report = {
        "mode": "no_token_rehearsal",
        "repo": "forceply/pgnvault",
        "revision": head_sha,
        "ref_name": args.ref_name,
        "version": args.version,
        "publish_order": EXPECTED_ORDER,
        "excluded_crates": sorted(PRIVATE_CRATES),
        "packages_verified": sorted(packages.keys()),
        "tarballs": inspections,
        "plan": plan,
        "passed": True,
    }
    args.report.parent.mkdir(parents=True, exist_ok=True)
    args.report.write_text(json.dumps(report, indent=2) + "\n")
    print(json.dumps(report, indent=2))
    return 0


if __name__ == "__main__":
    try:
        sys.exit(main())
    except Exception as exc:
        print(f"REHEARSAL_FAILED: {exc}", file=sys.stderr)
        sys.exit(1)
