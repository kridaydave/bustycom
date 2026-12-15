// A `static`'s arithmetic is folded at the width it declares: `2 * 200` for a `u8`
// does not wrap, it overflows, and a wrapped static is a wrong value nothing
// downstream can see.
static A: u8 = 2 * 200;

fn main() {
    println!("{}", A);
}
