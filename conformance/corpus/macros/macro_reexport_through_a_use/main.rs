// kind = "pass"
// stdout = "path 1\npath alias 2\nroot re-export\nuse 3\n42\n"
// exit = 0
// notes = "a shipped macro a dependency re-exported out of its module or root, spelled by path and by `use` — the renamed re-export is the spelling whose `use` bound no name before, and the path spelling beside it is what the record was added for"
//
// `anyhow` writes `pub use alloc::format;` and `pub use core::{concat,
// format_args, stringify};` in `pub mod __private`, and `bail!` expands to
// `::anyhow::__private::format_args!` / `format!`. A `macro` record carried
// `#[macro_export]` names at the crate root and nothing else, so that path was a
// record the image did not have; and a renamed re-export answered by path but not
// through a `use`, because a re-export carries no arms for an import to bind. Both
// spellings are here, so a half-mechanism fails this case.
// ---
use crier::tools::fmt;

fn main() {
    println!("{}", crier::tools::format!("path {}", 1));
    println!("{}", crier::tools::fmt!("path alias {}", 2));
    println!("{}", crier::concat!("root ", "re-export"));
    println!("{}", fmt!("use {}", 3));
    println!("{}", crier::three() + 39);
}
