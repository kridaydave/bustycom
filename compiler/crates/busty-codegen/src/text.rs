//! One writer for the LLVM text this crate emits.
//!
//! The emitters below build IR text as strings, and until this module existed
//! every line of it went through `format!`: a call site instantiates an
//! `Arguments` table, calls `alloc::fmt::format` and allocates a `String` for
//! the line, which it then copies into the module buffer and drops. Measured
//! under this workspace's release profile (`opt-level = "z"`, fat LTO, one
//! codegen unit), a two-placeholder site costs 64 B of `.text` and 28 B of
//! `.rodata`, and this crate has ~2.6k of them — ~170 kB of the shipped
//! `bustc`, resident in every compile (`scripts/image_budget.py`).
//!
//! [`disp`] is the replacement: one `#[inline(never)]` body per `T`, writing
//! straight into the module buffer with no intermediate `String`. It is
//! deliberately `Display`-generic rather than a set of integer arms, so a call
//! site is a call site and not a type decision — every value `format!("{v}")`
//! accepted, this accepts and renders identically.

use core::fmt::{Display, Write};

/// Append `value` as its `Display` impl renders it.
///
/// `#[inline(never)]` is the point rather than an optimisation hint: inlined,
/// each call site would re-expand the formatter and buy back none of the bytes
/// this exists to remove.
#[inline(never)]
pub fn disp<T: Display + ?Sized>(out: &mut String, value: &T) {
    let _ = out.write_fmt(format_args!("{}", value));
}

/// Append one formatted line, without the intermediate `String` `format!` builds.
///
/// `format!` renders into a fresh `String` and copies it into the module buffer;
/// this writes straight into the buffer. Inlined so the only code a call site
/// carries is the `Arguments` table it already built.
#[inline]
pub fn w(args: core::fmt::Arguments<'_>, out: &mut String) {
    let _ = core::fmt::Write::write_fmt(out, args);
}
