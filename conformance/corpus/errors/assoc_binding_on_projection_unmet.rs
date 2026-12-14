// kind = "error"
// code = "E0271"
//
// The other half of `where_clause_assoc_binding`, open carrier: the clause pins
// `Key` to a type the impl does not bind it to. `S::Item` is `N`, and `impl Pair
// for N` binds `Key` to `i64`, so asking for `u8` at the call is rustc's `E0271`.
// A rule that only checked that `N: Pair` holds would accept it. The closed
// carrier has its own case, because a resolve-phase diagnostic stops the build
// before the call is ever typed — one file holding both would prove only the
// first one.
// ---
trait Pair {
    type Key;
    fn key(&self) -> i64;
}

trait It {
    type Item;
    fn item(&self) -> i64;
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

struct S {
    v: i64,
}

impl It for S {
    type Item = N;
    fn item(&self) -> i64 {
        self.v
    }
}

fn open<I: It>(i: I) -> i64
where
    I::Item: Pair<Key = u8>,
{
    i.item()
}

fn main() {
    println!("{}", open(S { v: 4 }));
}
