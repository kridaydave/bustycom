// A struct inside a struct, an enum variant that carries fields, and a method
// that returns a struct.
struct Inner {
    n: i32,
}

struct Outer {
    inner: Inner,
    tag: bool,
}

impl Inner {
    fn doubled(&self) -> Inner {
        Inner { n: self.n * 2 }
    }
}

impl Outer {
    fn total(&self) -> i32 {
        let d = self.inner.doubled();
        match self.tag {
            true => d.n + 1,
            false => d.n,
        }
    }
}

fn main() {
    let o = Outer { inner: Inner { n: 5 }, tag: true };
    println!("{}", o.inner.n);
    println!("{}", o.total());
    let p = Outer { inner: Inner { n: 6 }, tag: false };
    println!("{}", p.total());
}
