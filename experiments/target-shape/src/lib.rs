//! The streaming front half: one front end, two scheduler modes, one read pass.
//!
//! The binary is a thin wrapper: `front` walks a tier one file at a time through
//! `flat_store::stream_with_store_shape` and writes what its [`rows::BundleRows`]
//! observer hands it, `read` walks the bundle one item at a time, and `verify`
//! compares the two row for row. `README.md` carries the measurement and
//! `results/peak.json` is the artifact it is rendered from.

pub mod bundle_write;
pub mod read;
pub mod rows;
pub mod verify;
