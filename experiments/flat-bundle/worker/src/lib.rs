//! The worker half of M5: read a flat bundle, materialise one item at a time,
//! and feed a backend that reads exactly what one item's IR holds.
//!
//! Two arms share this code, and the difference between them is the whole
//! measurement:
//!
//! - [`store::Store`] is the build-all shape: every item's rows appended to one
//!   global arena set, resident for the whole run.
//! - [`read::Bundle`] is the streaming shape: the index is held once (40 bytes
//!   an item), a worker reads one block with `pread`, materialises it, and drops
//!   it before the next.
//!
//! [`backend::optimise_body`] is the stand-in for the backend: it walks one
//! body's statements and allocates a machine-op graph, a register array, a dedupe
//! table and an artifact, which is where a real backend's memory goes.

pub mod backend;
pub mod read;
pub mod store;

pub use backend::{optimise_body, Irs, MachineOp, Outcome};
pub use read::Bundle;
pub use store::Store;
