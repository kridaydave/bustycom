// A `static`'s arithmetic is folded at the width it declares: `255 >> 9` for a `u8`
// does not wrap, it overflows, and a wrapped static is a wrong value nothing
// downstream can see.
static A: u8 = 255 >> 9;

fn main() {
    println!("{}", A);
}
