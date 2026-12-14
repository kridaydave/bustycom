// kind = "pass"
// stdout = "0 7\n2 3\n"
// exit = 0
//
// An `if` statement, then the tail tuple: rustc's statement grammar ends a leading
// block-like expression at its closing brace, so `(v / 10, v % 10)` is the block's
// tail and not a call whose callee is the `if`. ryu's `compute_pow5` and itoa's
// `div_rem_1e16` write exactly this guard-then-tuple, and the fast body parser read
// the trailer as a call and refused the whole body with `a call whose callee is not
// a path`. The empty-`then` form (`if c { } (a, b)`) is the same rule.
// ---
fn split(v: u32) -> (u32, u32) {
    if v < 10 {
        return (0, v);
    }
    (v / 10, v % 10)
}

fn main() {
    let (a, b) = split(7);
    println!("{} {}", a, b);
    let (a, b) = split(23);
    println!("{} {}", a, b);
}
