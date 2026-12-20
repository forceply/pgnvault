//! PgnVault Phase 1 test-only foundation (`pgnvault-testkit`).
//!
//! Independently authored from Edwards 1994 PGN specification, FIDE rules,
//! `PGNVAULT-CLEANROOM-1.0.0`, and `gigachess =0.6.0` public primitives.

#![forbid(unsafe_code)]

pub mod budgets;
pub mod expect;
pub mod fixtures;
pub mod freezes;
pub mod streaming;
