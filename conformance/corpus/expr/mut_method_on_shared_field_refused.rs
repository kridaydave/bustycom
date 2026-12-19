// kind = "error"
// code = "E0596"
//
// The plain-field half of the same rule. A `&mut self` receiver reached through
// a field was never checked for the reference it was reached through — the
// binding check looked at a bare local and skipped everything else — so a
// `&self` method could call a `&mut self` method of a field and write what it
// was only lent. rustc's `E0596` on `self.inner`, the place the borrow is taken
// of, and the name does not matter: this one is not in any table.
// ---
struct Inner {
    n: u64,
}

impl Inner {
    fn bump(&mut self, v: u64) {
        self.n += v;
    }
}

struct Outer {
    inner: Inner,
}

impl Outer {
    fn bad(&self, v: u64) {
        self.inner.bump(v);
    }
    fn total(&self) -> u64 {
        self.inner.n
    }
}

fn main() {
    let o = Outer { inner: Inner { n: 1 } };
    o.bad(2);
    println!("{}", o.total());
}
