// kind = "pass"
// stdout = "1 2\n1 2\n"
// exit = 0
//
// `&arr` is typed as a slice, and the borrow still carries the array's length: a
// pattern over it is as fixed as the array's, so `[x, y]` against `&a` is
// irrefutable and a `match` arm naming both elements covers the value. A slice
// whose length no type fixes — `&a[..]`, `&v` — stays refutable, which is why
// the same pattern there needs an `else`.
// ---
fn main() {
    let a = [1i64, 2];
    let [x, y] = &a;
    println!("{x} {y}");
    match &a {
        [p, q] => println!("{p} {q}"),
        _ => println!("other"),
    }
}
