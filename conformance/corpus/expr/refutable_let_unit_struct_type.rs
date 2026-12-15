// kind = "error"
// code = "E0308"
//
// A bare name that resolves to a unit struct is that struct's value in pattern
// position, so a `let` head naming `U` over a `u8` asks for a `U`: rustc's mismatched
// types, naming `U` as "interpreted as a unit struct, not a new binding".
// ---
struct U;

fn main() {
    let n: u8 = 7;
    let U = n;
    println!("{}", n);
}
