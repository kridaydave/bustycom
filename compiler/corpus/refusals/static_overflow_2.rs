// A `static`'s arithmetic is folded at the width it declares: `0 - 1` for a `u32`
// does not wrap, it overflows, and a wrapped static is a wrong value nothing
// downstream can see.
static A: u32 = 0 - 1;

fn main() {
    println!("{}", A);
}
