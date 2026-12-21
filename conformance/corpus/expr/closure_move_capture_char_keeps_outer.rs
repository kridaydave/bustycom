// kind = "pass"
// stdout = "outer x\ninner x\n"
// exit = 0
//
// A `char` captured by `move` and read after the closure was built printed a NUL
// byte where rustc prints `x`.
//
// A `char` is a four-byte scalar whose zero is a legal character, so the zeroed
// capture printed rather than trapping — the same take as the integers above,
// seen through a type whose zero is not a number anybody would notice.
// ---
fn main() {
    let c = 'x';
    let f = move || c;
    println!("outer {}", c);
    println!("inner {}", f());
}
