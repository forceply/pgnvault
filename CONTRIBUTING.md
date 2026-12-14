# Contributing

Read AGENTS.md and the active OpenSpec before work. Open a scoped proposal before semantic/API changes. Preserve source provenance, pin inputs, and provide executable tests and benchmark receipts. Use `openspec validate --all --strict`, `cargo fmt --all --check`, `cargo clippy --locked --all-targets --all-features -- -D warnings` and `cargo test --locked --all-features`. Public CI uses lawful synthetic or redistributable fixtures only. Keep experiments isolated. Do not publish or migrate consumers without explicit acceptance.
