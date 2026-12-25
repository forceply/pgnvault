# First-publication Cargo compatibility

The non-publishing rehearsal at `92504c5` (Actions run 51773437196) passed
Rust 1.89 formatting, Clippy and tests, but failed packaging the driver:
Cargo 1.89 attempted to resolve the as-yet unpublished `pgnvault-core` from
crates.io while packaging multiple workspace crates.

On the identical checkout and with all three crate names absent from crates.io,
Cargo 1.97.1 successfully packaged all three publishable crates together using
its workspace staging behavior. The no-token rehearsal verified archive
contents and package order. A separate Cargo 1.97.1 core `cargo publish
--locked --dry-run` built the unpacked archive and reproduced identical
bytes without uploading.

The release pipeline retains Rust 1.89 compilation, tests and MSRV, but uses
the same pinned Cargo 1.97.1 for rehearsal archive packaging, tag-triggered
archive reproduction and sequential dry-run/publish. No receipt checks,
registry checks, benchmark gates or consumer requirements are relaxed.
