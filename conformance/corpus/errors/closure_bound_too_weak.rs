// kind = "error"
// code = "E0525"
//
// The closure writes what it captured, so it is `FnMut`; the bound asks for `Fn`,
// which is the stronger promise.
// ---
fn apply<F: Fn(i64) -> i64>(f: F, x: i64) -> i64 {
    f(x)
}

fn main() {
    let mut n = 0;
    let mut bump = |x: i64| {
        n = n + x;
        n
    };
    println!("{}", apply(bump, 1));
}
