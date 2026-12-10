// Refused by name. (rustc compiles this: the bound `C: Push<u8>` is what selects
// the impl, and this build checks the body at its instantiation, where the
// receiver alone cannot tell `Push<u8>` from `Push<i16>`.)
//
// One generic trait implemented twice on one type, and a method call whose
// written argument fits both impls: selecting the impl is a question the bound
// answers and this build has no row for at an instantiation.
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
