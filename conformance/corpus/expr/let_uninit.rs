// kind = "pass"
// stdout = "5\n10\n42\n"
// exit = 0
//
// `let` with no initializer: a binding filled in by a later statement, one the
// two branches of an `if` must both fill, and one assigned twice under `mut`.
// ---
fn main() {
    let x;
    x = 5;
    println!("{}", x);
    let y: i64;
    if x > 0 {
        y = x * 2;
    } else {
        y = 0;
    }
    println!("{}", y);
    let mut z: i64;
    z = 1;
    z = z + 41;
    println!("{}", z);
}
