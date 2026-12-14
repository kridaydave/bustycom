// kind = "error"
// code = "E0271"
//
// The same wrong binding carried by a subject that names no parameter: the Item
// of `W`, pinned to `u8` where the impl binds it to `i64`. The subject is settled
// by the declaration, so the check runs at the end of registration rather than at a
// call, and rustc's answer is `E0271` either way.
// ---
trait Pair {
    type Key;
    fn key(&self) -> i64;
}

struct N {
    k: i64,
}

impl Pair for N {
    type Key = i64;
    fn key(&self) -> i64 {
        self.k
    }
}

trait Items {
    type Item;
}

struct W {
    q: i64,
}

impl Items for W {
    type Item = N;
}

fn closed() -> i64
where
    <W as Items>::Item: Pair<Key = u8>,
{
    9
}

fn main() {
    let n = N { k: 1 };
    println!("{}", closed());
    println!("{}", n.key());
}
