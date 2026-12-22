// kind = "pass"
// stdout = "outer 3\ninner 3\n"
// exit = 0
//
// The narrow width of the same take: a `u8` captured by `move` and read after the
// closure was built printed `outer 0` where rustc prints `3`.
//
// It is its own case because the take wrote the width it was told the value had,
// and a byte-wide slot is the one where a store of the wrong size is invisible in
// a wider read — the `u64` case above would not show a one-byte zeroing.
// ---
fn main() {
    let q: u8 = 3;
    let f = move || q;
    println!("outer {}", q);
    println!("inner {}", f());
}
