// kind = "error"
// code = "E0599"
//
// A clause on an `impl` block's projection is a condition on the block, not on a
// call: `H<u32>` whose `Item` is no `Pair` never had the method, which is what
// rustc says — the method exists for the struct and its trait bounds do not hold.
// The violating instantiation is the receiver, which is the only place the
// clause can be asked.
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

impl Has for i64 {
    type Item = i64;
}

impl Pair for i64 {
    fn key(&self) -> i64 {
        *self
    }
}

struct H<T: Has> {
    v: T,
}

impl<T: Has> H<T>
where
    T::Item: Pair,
{
    fn ok(&self) -> i64 {
        1
    }
}

fn main() {
    let b = H::<u32> { v: 1u32 };
    println!("{}", b.ok());
}
