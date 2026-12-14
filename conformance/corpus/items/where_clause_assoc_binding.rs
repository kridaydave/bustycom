// kind = "pass"
// stdout = "4\n22\n9\n"
// exit = 0
//
// A `where` clause whose subject is an associated type and whose bound pins a
// name on it — `where I::Item: Pair<Key …>` with `Key` pinned to `i64`. serde's
// `MapDeserializer` writes the plain form of this clause, and a crate that needs
// `Pair::Key` to be a concrete type writes the pinned one; rustc accepts it and
// holds every call to the binding the impl it lands on gives.
//
// Two carriers, one question. The first two rows are the open form — the clause is
// a promise about each instantiation, judged at the call against what `impl It for
// S` binds. The third is the closed form, a subject that names no parameter, where
// the clause is settled by the declaration itself.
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

fn good<I: It>(i: I) -> i64
where
    I::Item: Pair<Key = i64>,
{
    i.item()
}

fn qualified<I: It>(i: I) -> i64
where
    <I as It>::Item: Pair<Key = i64>,
{
    i.item() + 18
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
    <W as Items>::Item: Pair<Key = i64>,
{
    9
}

fn main() {
    println!("{}", good(S { v: 4 }));
    println!("{}", qualified(S { v: 4 }));
    println!("{}", closed());
}
