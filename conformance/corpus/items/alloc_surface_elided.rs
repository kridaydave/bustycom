// kind = "pass"
// stdout = "1 9\n"
// exit = 0
//
// A crate that names nothing in the `alloc` crate's surface: `vec!`/`Vec`, a
// method call and `println!` — no `Layout`, no `Cow`, no `to_owned`, no `alloc`.
// The floor's `__busty_alloc_crate` module and the prelude's re-exports of it are
// both elided here, and the thing this case can fail on is the other direction of
// that decision: if the prelude kept the fragment while the floor dropped the
// module, the surface's own `pub use crate::__busty_alloc_crate::…` is an import
// no program wrote and every case with a `println!` refuses. The demanded side is
// `items/alloc_crate_surface.rs`; the floor side is `items/drop_result_payload.rs`,
// whose `core::str` items vanish when the scan floor is gated wrongly.
// ---
fn main() {
    let mut values: Vec<u32> = Vec::new();
    values.push(7);
    values.push(9);
    println!("{} {}", values.len() - 1, values.pop().unwrap());
}
