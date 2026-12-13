// kind = "error"
// code = "E0277"
//
// The same clause written on the method instead of the block: the method exists
// for every `H<T>`, so rustc answers the instantiation at the call with the bound
// it breaks rather than with "no such method". Both spellings are here because
// they are two codes, and a check that only reaches one of them leaves the other
// accepting.
// ---
trait Pair {
    fn key(&self) -> i64;
}

trait Has {
    type Item;
}

impl Has for u32 {
    type Item = u32;
}

impl Pair for i64 {
    fn key(&self) -> i64 {
        *self
    }
}

struct H<T> {
    v: T,
}

impl<T: Has> H<T> {
    fn ok(&self) -> i64
    where
        T::Item: Pair,
    {
        1
    }
}

fn main() {
    let b = H { v: 1u32 };
    println!("{}", b.ok());
}
