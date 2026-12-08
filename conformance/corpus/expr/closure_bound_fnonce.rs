// kind = "pass"
// stdout = "1\n1\n1\n"
// exit = 0
//
// A `FnMut` closure satisfies an `FnOnce` bound: the call site is what names the
// trait, and the closure implements the weaker one. The call consumes the closure
// — not the parameter, which is what `F: FnOnce` is chosen for in the callee.
// ---
fn once<F: FnOnce() -> i64>(f: F) -> i64 {
    f()
}

fn main() {
    let mut n = 0i64;
    let bump = || {
        n = n + 1;
        n
    };
    println!("{}", once(bump));
    println!("{}", n);
    let take = move || n;
    println!("{}", once(take));
}
