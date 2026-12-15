// A `static`'s initialiser is type-checked like any other expression: a `u8`
// literal where an `i64` is declared is E0308, and this build used to accept it and
// read the widened value.
static A: i64 = 1u8;

fn main() {
    println!("{}", A);
}
