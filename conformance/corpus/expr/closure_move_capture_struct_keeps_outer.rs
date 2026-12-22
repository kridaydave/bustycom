// kind = "pass"
// stdout = "outer 7 9 inner 16\n"
// exit = 0
//
// A two-field `Copy` struct captured by `move` and read by field after the closure
// was built printed `outer 0 0` where rustc prints `outer 7 9`.
//
// Both fields, not the first: the whole value was taken, so the shape is a copy of
// an aggregate whose layout is larger than one register — the `inner` field sum is
// right on both sides, which is what makes the outer read the only witness.
// ---
#[derive(Clone, Copy)]
struct Pair {
    a: u64,
    b: u8,
}

fn main() {
    let p = Pair { a: 7, b: 9 };
    let f = move || p.a + p.b as u64;
    println!("outer {} {} inner {}", p.a, p.b, f());
}
