// A `dyn` object of a trait that takes a type parameter, written *without* its
// argument: rustc's E0107. `dyn Push<u8>` itself is a trait object built at that
// argument; the bare name is the same mistake from the other side.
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
