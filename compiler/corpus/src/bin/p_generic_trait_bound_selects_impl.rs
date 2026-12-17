// One generic trait implemented twice on one type, and a method call inside a body
// bounded by `C: Push<u8>`: the bound names the argument list, and it is what picks
// the impl where the receiver and the written argument alone cannot (`1` fits both
// `Push<u8>` and `Push<i16>`). Promoted from
// `compiler/corpus/refusals/generic_trait_two_arguments.rs`, which this build used
// to refuse by name because it checked the body at its instantiation with no row for
// the bound's own arguments.
trait Push<T> {
    fn push(&mut self, value: T);
}

struct Bytes {
    n: i64,
}

impl Push<u8> for Bytes {
    fn push(&mut self, value: u8) {
        self.n = value as i64;
    }
}

impl Push<i16> for Bytes {
    fn push(&mut self, value: i16) {
        self.n = value as i64;
    }
}

fn one<C: Push<u8>>(c: &mut C) {
    c.push(1);
}

fn main() {
    let mut bytes = Bytes { n: 0 };
    one(&mut bytes);
    println!("{}", bytes.n);
}
