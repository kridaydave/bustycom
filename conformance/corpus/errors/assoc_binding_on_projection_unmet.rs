// kind = "error"
// code = "E0271"
//
// The other half of `where_clause_assoc_binding`: the clause pins `Key` to a type
// the impl does not bind it to. `S::Item` is `N`, and `impl Pair for N` binds
// `Key` to `i64`, so asking for `u8` is wrong in both carriers — once at the call,
// where the open subject settles, and once at the declaration, where the closed
// subject does. A rule that only checked that `N: Pair` holds would accept both.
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
    println!("{}", open(S { v: 4 }));
    println!("{}", closed());
}
