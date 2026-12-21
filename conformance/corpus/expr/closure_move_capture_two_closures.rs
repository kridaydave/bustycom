// kind = "pass"
// stdout = "outer 5\ninner 6 7\n"
// exit = 0
//
// Two `move` closures over one `Copy` local: rustc copies the value into each
// environment, so both calls answer and the binding is still readable. Here the
// first capture emptied the place and the second copied what was left of it, so the
// row printed `outer 0` and `inner 6 2` — the second closure's `+ 2` over a zero.
//
// Neither the call count nor the outer read alone names that: a single closure's
// wrong value reads as one bad copy, and this row is the one where the second
// environment was filled from the first take's hole.
// ---
fn main() {
    let t = 5u64;
    let f1 = move || t + 1;
    let f2 = move || t + 2;
    println!("outer {}", t);
    println!("inner {} {}", f1(), f2());
}
