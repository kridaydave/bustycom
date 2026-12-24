// The slice half of the same shape: a `Deref<Target = [u8]>` read as a value
// where `&[u8]` is declared. rustc's E0308 is `expected &[u8], found [u8]`; the
// reader shapes (`(**b).len()`, `(**b).first()`) are programs in
// `src/bin/p120_deref_target_readers.rs`.
use std::ops::Deref;

struct Bytes(Vec<u8>);

impl Deref for Bytes {
    type Target = [u8];
    fn deref(&self) -> &[u8] {
        &self.0
    }
}

fn get(b: &Bytes) -> &[u8] {
    (**b)
}

fn main() {
    let b = Bytes(vec![1, 2]);
    println!("{}", get(&b).len());
}
