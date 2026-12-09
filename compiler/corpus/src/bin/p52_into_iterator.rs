use core::iter::IntoIterator;

trait Feed {
    type Item;
    fn amount(&self) -> i64;
}

struct Feed1 { v: i64 }

impl Feed for Feed1 {
    type Item = i64;
    fn amount(&self) -> i64 { self.v }
}

fn count<I>(iter: I) -> i64
where
    I: IntoIterator<Item = i64>,
{
    0
}

struct Holder<I: IntoIterator<Item = i64>> {
    inner: I,
}

fn main() {
    let v: Vec<i64> = Vec::new();
    println!("{}", count(v));
    let a = [1i64, 2, 3];
    println!("{}", count(a));
    let h = Holder { inner: [4i64, 5] };
    println!("{}", h.inner.len());
}
