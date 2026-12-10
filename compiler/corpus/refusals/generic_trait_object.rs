// A `dyn` object of a trait that takes a type parameter. `dyn Push<u8>` is
// refused where its argument list is read; the bare name is the same mistake
// from the other side, and it is rustc's E0107 rather than an object this build
// would give the declaration's own method set.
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

fn take(value: &dyn Push) {
    let _ = value;
}

fn main() {
    let bytes = Bytes { n: 0 };
    take(&bytes);
    println!("{}", bytes.n);
}
