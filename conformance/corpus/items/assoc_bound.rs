// kind = "pass"
// stdout = "6\n14\n"
// exit = 0
//
// An associated-type binding in a bound: a `Feed` bound whose `Item` is `i64` says
// both that the instantiation implements `Feed` and what its `Item` is. The binding
// is carried through the bound — in a `where` clause and in a parameter list — and
// a call is judged against what the impl binds `Item` to.
// ---
trait Feed {
    type Item;
    fn amount(&self) -> i64;
}

struct Feed1 {
    v: i64,
}

impl Feed for Feed1 {
    type Item = i64;
    fn amount(&self) -> i64 {
        self.v
    }
}

fn count<F>(f: F) -> i64
where
    F: Feed<Item = i64>,
{
    f.amount() + 1
}

struct Holder<F: Feed<Item = i64>> {
    inner: F,
}

impl<F: Feed<Item = i64>> Holder<F> {
    fn total(&self) -> i64 {
        self.inner.amount() * 2
    }
}

fn main() {
    let a = Feed1 { v: 5 };
    println!("{}", count(a));
    let b = Holder { inner: Feed1 { v: 7 } };
    println!("{}", b.total());
}
