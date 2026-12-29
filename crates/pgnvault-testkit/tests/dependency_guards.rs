#![forbid(unsafe_code)]

use std::path::PathBuf;
use std::process::Command;

use pgnvault_testkit::freezes::ULTRACHESS_MIT_SHA256;

fn workspace_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .to_path_buf()
}

fn run_cargo(args: &[&str]) -> String {
    let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".to_string());
    let output = Command::new(&cargo)
        .current_dir(workspace_root())
        .args(args)
        .output()
        .unwrap_or_else(|e| panic!("failed to run `{cargo} {args:?}`: {e}"));
    assert!(
        output.status.success(),
        "`cargo {args:?}` failed:\nstdout: {}\nstderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).unwrap()
}

/// Pure-Rust FIPS 180-4 SHA-256 hex digest (portable across Linux, macOS, and Windows).
fn sha256_hex(data: &[u8]) -> String {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4,
        0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe,
        0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f,
        0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7,
        0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc,
        0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b,
        0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116,
        0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
        0xc67178f2,
    ];
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];

    let bit_len = (data.len() as u64) * 8;
    let mut msg = data.to_vec();
    msg.push(0x80);
    while (msg.len() % 64) != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bit_len.to_be_bytes());

    for chunk in msg.chunks_exact(64) {
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes(chunk[i * 4..i * 4 + 4].try_into().unwrap());
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }

        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh] = h;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let temp1 = hh
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let temp2 = s0.wrapping_add(maj);

            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(temp1);
            d = c;
            c = b;
            b = a;
            a = temp1.wrapping_add(temp2);
        }

        h[0] = h[0].wrapping_add(a);
        h[1] = h[1].wrapping_add(b);
        h[2] = h[2].wrapping_add(c);
        h[3] = h[3].wrapping_add(d);
        h[4] = h[4].wrapping_add(e);
        h[5] = h[5].wrapping_add(f);
        h[6] = h[6].wrapping_add(g);
        h[7] = h[7].wrapping_add(hh);
    }

    let mut hex = String::with_capacity(64);
    for word in h {
        use std::fmt::Write;
        write!(&mut hex, "{word:08x}").unwrap();
    }
    hex
}

#[test]
fn guard_single_nominal_identity_zero_duplicates() {
    let dup = run_cargo(&["tree", "-d", "--workspace", "--all-features"]);
    assert!(
        dup.trim().is_empty(),
        "expected zero duplicate crate versions across workspace, got:\n{dup}"
    );
}

#[test]
fn guard_pgnvault_core_pin_and_forbidden_dependencies() {
    let tree = run_cargo(&["tree", "-p", "pgnvault-core", "--all-features"]);
    assert!(
        tree.contains("gigachess v0.6.1"),
        "pgnvault-core must pin gigachess v0.6.1, got:\n{tree}"
    );
    for forbidden in ["chessdb", "cbvault", "shakmaty", "pgn-reader"] {
        assert!(
            !tree.contains(forbidden),
            "pgnvault-core MUST NOT depend on `{forbidden}`, got:\n{tree}"
        );
    }
}

#[test]
fn guard_zero_copyleft_licenses_across_workspace() {
    let tree = run_cargo(&["tree", "--workspace", "--all-features", "-f", "{p} | {l}"]);
    for line in tree.lines() {
        let Some(license_col) = line.split('|').nth(1) else {
            continue;
        };
        let lower = license_col.to_ascii_lowercase();
        for forbidden_lic in ["gpl", "agpl", "lgpl", "mpl", "cc-by-sa", "eupl"] {
            assert!(
                !lower.contains(forbidden_lic),
                "copyleft/weak-copyleft license `{forbidden_lic}` forbidden in workspace: {line}"
            );
        }
    }
}

#[test]
fn guard_required_mit_notices_and_forbid_unsafe() {
    let root = workspace_root();
    let license = std::fs::read_to_string(root.join("LICENSE")).expect("LICENSE missing");
    assert!(license.contains("MIT License"));

    let notices =
        std::fs::read_to_string(root.join("THIRD_PARTY_NOTICES.md")).expect("notices missing");
    assert!(notices.contains("gigachess"));
    assert!(notices.contains("gigachess =0.6.1"));
    assert!(notices.contains("5f9ff3718e0c56f3d515cf0902da08e223bf465470cbab7373160b65adad9e7f"));
    assert!(notices.contains("UltraChess-MIT.txt"));

    let ultra_bytes =
        std::fs::read(root.join("licenses/UltraChess-MIT.txt")).expect("UltraChess-MIT missing");
    assert_eq!(sha256_hex(&ultra_bytes), ULTRACHESS_MIT_SHA256);

    let core_lib = std::fs::read_to_string(root.join("crates/pgnvault-core/src/lib.rs")).unwrap();
    assert!(core_lib.contains("#![forbid(unsafe_code)]"));

    let freezes_doc =
        std::fs::read_to_string(root.join("crates/pgnvault-testkit/NORMATIVE-FREEZES.md")).unwrap();
    for marker in [
        "Erratum C4(a)",
        "Erratum C4(b)",
        "Erratum C4(c)",
        "Erratum C4(d)",
        "Erratum C2",
        "Erratum C3",
        "REQ-GC-01",
    ] {
        assert!(
            freezes_doc.contains(marker),
            "NORMATIVE-FREEZES.md missing {marker}"
        );
    }
}

#[test]
fn guard_pgnvault_driver_pins_and_chessdb_notice() {
    let tree = run_cargo(&["tree", "-p", "pgnvault-driver", "--all-features"]);
    assert!(
        tree.contains("gigachess v0.6.1"),
        "missing gigachess 0.6.1:\n{tree}"
    );
    assert!(
        tree.contains("chessdb v0.5.0"),
        "missing chessdb 0.5.0:\n{tree}"
    );
    assert!(
        tree.contains("chessdb-exec v0.5.0"),
        "missing chessdb-exec 0.5.0:\n{tree}"
    );
    for forbidden in ["cbvault", "shakmaty", "pgn-reader"] {
        assert!(
            !tree.contains(forbidden),
            "pgnvault-driver MUST NOT depend on `{forbidden}`, got:\n{tree}"
        );
    }

    let root = workspace_root();
    let driver_lib =
        std::fs::read_to_string(root.join("crates/pgnvault-driver/src/lib.rs")).unwrap();
    assert!(driver_lib.contains("#![forbid(unsafe_code)]"));

    let notice_bytes =
        std::fs::read(root.join("licenses/ChessDB-NOTICE.txt")).expect("ChessDB-NOTICE missing");
    assert_eq!(
        sha256_hex(&notice_bytes),
        "15d2a5c39c4158c1c602cba67e18f382831ae896473f2364c9054f9f6689fd31"
    );
}

#[test]
fn guard_publishable_crates_bundle_exact_license_and_notices() {
    let root = workspace_root();
    let root_license = std::fs::read(root.join("LICENSE")).unwrap();
    let root_notices = std::fs::read(root.join("THIRD_PARTY_NOTICES.md")).unwrap();
    let root_ultra = std::fs::read(root.join("licenses/UltraChess-MIT.txt")).unwrap();
    let root_chessdb = std::fs::read(root.join("licenses/ChessDB-NOTICE.txt")).unwrap();
    let root_cbvault = std::fs::read(root.join("licenses/CBVault-MIT.txt")).unwrap();
    let root_oschess = std::fs::read(root.join("licenses/oschess-cb-bridge-MIT.txt")).unwrap();

    for crate_name in ["pgnvault-core", "pgnvault-driver", "pgnvault"] {
        let dir = root.join("crates").join(crate_name);
        assert_eq!(
            std::fs::read(dir.join("LICENSE")).unwrap(),
            root_license,
            "{crate_name} LICENSE drift"
        );
        assert_eq!(
            std::fs::read(dir.join("licenses/UltraChess-MIT.txt")).unwrap(),
            root_ultra,
            "{crate_name} UltraChess-MIT drift"
        );
        assert_eq!(
            std::fs::read(dir.join("licenses/CBVault-MIT.txt")).unwrap(),
            root_cbvault,
            "{crate_name} CBVault-MIT drift"
        );
        assert_eq!(
            std::fs::read(dir.join("licenses/oschess-cb-bridge-MIT.txt")).unwrap(),
            root_oschess,
            "{crate_name} oschess-cb-bridge-MIT drift"
        );
        if crate_name == "pgnvault-core" {
            let core_notice = std::fs::read_to_string(dir.join("THIRD_PARTY_NOTICES.md")).unwrap();
            assert!(
                core_notice.contains("UltraChess-MIT.txt")
                    && core_notice.contains("flate2")
                    && core_notice.contains("ruzstd"),
                "pgnvault-core THIRD_PARTY_NOTICES.md missing required core notices"
            );
            assert!(
                !core_notice.contains("ChessDB-NOTICE.txt"),
                "pgnvault-core THIRD_PARTY_NOTICES.md must not link to omitted ChessDB-NOTICE.txt"
            );
            assert!(
                !dir.join("licenses/ChessDB-NOTICE.txt").exists(),
                "pgnvault-core should not bundle ChessDB-NOTICE.txt"
            );
        } else {
            assert_eq!(
                std::fs::read(dir.join("THIRD_PARTY_NOTICES.md")).unwrap(),
                root_notices,
                "{crate_name} THIRD_PARTY_NOTICES drift"
            );
            assert_eq!(
                std::fs::read(dir.join("licenses/ChessDB-NOTICE.txt")).unwrap(),
                root_chessdb,
                "{crate_name} ChessDB-NOTICE drift"
            );
        }
    }
    let testkit_toml =
        std::fs::read_to_string(root.join("crates/pgnvault-testkit/Cargo.toml")).unwrap();
    assert!(
        testkit_toml.contains("publish = false"),
        "pgnvault-testkit must remain publish = false"
    );
}
