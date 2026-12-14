// kind = "pass"
// stdout = "Some(1)\nSome(2)\nNone\nSome(7) 1\nSome(3) 1\n"
// exit = 0
//
// `o.or_else(f)` is the option itself when it holds a payload, the closure's
// otherwise — and the closure runs only on the empty branch, which is what the
// counter shows: one call on each program, never two. Nothing is read out of the
// payload, so this is the one `Option` adapter that hands a whole value over.
// ---
fn pick(a: Option<i32>, b: Option<i32>) -> Option<i32> {
    a.or_else(|| b)
}

fn main() {
    println!("{:?}", pick(Some(1), Some(2)));
    println!("{:?}", pick(None, Some(2)));
    println!("{:?}", pick(None, None));
    let a: Option<i32> = None;
    let mut calls = 0;
    let r = a.or_else(|| {
        calls += 1;
        Some(7)
    });
    println!("{:?} {}", r, calls);
    let b: Option<i32> = Some(3);
    let r2 = b.or_else(|| {
        calls += 1;
        Some(9)
    });
    println!("{:?} {}", r2, calls);
}
