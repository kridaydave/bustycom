//! The shape `anyhow`'s `pub mod __private` writes: a macro out of a crate the
//! compiler **ships**, re-exported out of a module — once under its own name and
//! once renamed — and one re-exported at the crate root.

extern crate alloc;

pub mod tools {
    pub use alloc::format;
    pub use alloc::format as fmt;
}

pub use core::concat;

pub fn three() -> i64 {
    3
}
