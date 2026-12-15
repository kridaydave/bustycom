// A `static`'s arithmetic is folded at the width it declares: `65535 + 1` for a `u16`
// does not wrap, it overflows, and a wrapped static is a wrong value nothing
// downstream can see.
static A: u16 = 65535 + 1;

fn main() {
    println!("{}", A);
}
