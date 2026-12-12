// `outer.rs`'s own `mod inner;` children live in `outer/`, so the macro-produced
// declaration below resolves to `outer/inner.rs` (which returns 2), never the
// decoy `inner.rs` beside this file (which returns 1).
macro_rules! decl { ($name:ident) => { mod $name; } }
decl!(inner);
pub fn run() -> i64 { inner::which() }
