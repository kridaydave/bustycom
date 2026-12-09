trait Feed {
    type Item;
    fn amount(&self) -> i64;
}

struct Feed1 {
    v: i64,
}

struct Feed2 {
    v: i64,
}

impl Feed for Feed1 {
    type Item = i64;
    fn amount(&self) -> i64 {
        self.v
    }
}

impl Feed for Feed2 {
    type Item = bool;
    fn amount(&self) -> i64 {
        self.v + 100
    }
}

fn count<F>(f: F) -> i64
where
    F: Feed<Item = i64>,
{
    f.amount() + 1
}

struct Holder<F> {
    inner: F,
}

impl<F> Holder<F>
where
    F: Feed<Item = i64>,
{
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
