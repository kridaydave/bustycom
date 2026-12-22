// kind = "pass"
// stdout = "outer 18446744073709551615\ninner 18446744073709551615\n"
// exit = 0
//
// A `move` closure over a `Copy` local copies the value: the binding keeps it and
// rustc reads it again after the closure was built. A capture lowered as a take
// whatever the type zeroed the place it copied from, so the outer read of a `u64`
// captured by `move` printed `outer 0` and exited 0 where rustc prints the value.
//
// The width is the shape, and the full-range literal is the value a zeroed slot is
// least likely to be mistaken for: `0` is a plausible `u64`, and the `inner` line
// proves the closure took the value either way.
// ---
fn main() {
    let q: u64 = 18446744073709551615;
    let f = move || q;
    println!("outer {}", q);
    println!("inner {}", f());
}
