// A macro-produced `mod inner;` inside the module file `outer.rs` must resolve in
// `outer/` — rustc's rule for a submodule of `outer.rs` — not beside `outer.rs`.
// A decoy `inner.rs` sits next to `outer.rs` and its `which` returns 1; the correct
// `outer/inner.rs` returns 2. rustc runs this and prints 2, so a compiler that
// loads the decoy prints 1. The crate root (`lib.rs`) and any `mod.rs` are not
// affected: this only fires from a non-root module file.
mod outer;
pub fn main() { println!("{}", outer::run()); }
