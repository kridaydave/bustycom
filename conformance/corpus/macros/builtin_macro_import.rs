// kind = "pass"
// stdout = "<42>\n{} suffix\n7u8\n"
// exit = 0
//
// A `use` that names a macro rather than an item: proc-macro2 opens
// `src/fallback.rs` with `use alloc::format;` and anyhow writes
// `use core::{concat, format_args, stringify};`, and rustc binds the macro in the
// macro namespace and expands the calls that follow. This build answers an
// invocation by its one-segment name, so such an import binds nothing — the same
// shape `use alloc::vec::Vec;` has — and before this rule every one of them was
// refused as a module that does not carry the name.
// ---
extern crate alloc;

use alloc::format;
use core::{concat, stringify};

fn main() {
    println!("{}", format!("<{}>", 42));
    println!("{}", concat!("{}", " suffix"));
    println!("{}", format!(concat!("{}", stringify!(u8)), 7u8));
}
