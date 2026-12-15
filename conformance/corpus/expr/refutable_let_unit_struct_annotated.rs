// kind = "error"
// code = "E0308"
//
// A unit struct's name in a `let` head is that struct's value, and the annotation is
// the type it is read against: `U` over a `u8` is rustc's mismatched types, naming
// `U` as "interpreted as a unit struct, not a new binding". With a written type the
// head skipped the check entirely and compiled as a fresh binding of the name `U`.
// ---
struct U;

fn main() {
    let n: u8 = 7;
    let U: u8 = n;
    println!("{}", n);
}
