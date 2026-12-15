// kind = "pass"
// stdout = "Some(2)\nSome(12)\nSome(\"a!\")\n"
// exit = 0
//
// TLDR: an arm that binds `Some(n)` over `&mut x` writes through `n` into `x`,
// which is the one thing a payload bound by value cannot do.
//
// rustc's default binding mode for a `&mut` scrutinee is `ref mut`: the payload
// binds as `&mut i64` (a copy is still bound by reference — rustc hands out
// `&mut i64` for `Some(n)` over `&mut Option<i64>`), so a write through `*n`
// reaches the option the match borrowed. Bound by value, `n` was an `i64` and the
// write was
// `E0614: type i64 cannot be dereferenced` — a hard error on a program rustc
// accepts, not a refusal a build system could classify. Bound `&` instead of
// `&mut`, the same arm was `E0596` and a `String` payload could not be pushed to.
// Every line below prints the value the arm wrote, so a build that binds the
// payload by value prints the original and one that drops the write prints `1`.
// ---
fn main() {
    let mut x: Option<i64> = Some(1);
    match &mut x {
        Some(n) => *n += 1,
        None => {}
    }
    println!("{:?}", x);

    let mut y: Option<i64> = Some(4);
    if let Some(n) = &mut y {
        *n *= 3;
    }
    println!("{:?}", y);

    let mut s: Option<String> = Some(String::from("a"));
    match &mut s {
        Some(t) => t.push('!'),
        None => {}
    }
    println!("{:?}", s);
}
