//! PgnVault facade crate re-exporting `pgnvault-core` and optional `pgnvault-driver`.

#![forbid(unsafe_code)]

pub use pgnvault_core as core;
pub use pgnvault_core::*;

#[cfg(feature = "driver")]
pub use pgnvault_driver as driver;
