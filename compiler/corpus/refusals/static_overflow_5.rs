// A `static`'s arithmetic is folded at the width it declares: `-100 - 100` for a `i8`
// does not wrap, it overflows, and a wrapped static is a wrong value nothing
// downstream can see.
static A: i8 = -100 - 100;

fn main() {
    println!("{}", A);
}
