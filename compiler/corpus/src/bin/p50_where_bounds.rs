// A `where` clause on an `impl` block and on a method: `impl<T> Show for Holder<T>
// where T: Show` is `impl<T: Show> Show for Holder<T>`, and a method's clause may
// constrain its own parameter (`I: Show`) or one of the impl's (`T: Show`), which is
// what `impl FromIterator for VersionReq { fn from_iter<I>(iter: I) where I: ... }`
// writes in semver.

trait Show {
    fn show(&self) -> i64;
}

struct Num {
    v: i64,
}

impl Show for Num {
    fn show(&self) -> i64 {
        self.v
    }
}

struct Holder<T> {
    value: T,
}

impl<T> Show for Holder<T>
where
    T: Show,
{
    fn show(&self) -> i64 {
        self.value.show() + 1
    }
}

struct Wrap<T> {
    inner: T,
}

impl<T> Wrap<T> {
    fn pick<I>(&self, other: I) -> i64
    where
        I: Show,
    {
        other.show()
    }

    fn wide<U>(&self, u: U) -> i64
    where
        T: Show,
        U: Show,
    {
        self.inner.show() + u.show()
    }
}

fn main() {
    let h = Holder { value: Num { v: 5 } };
    println!("{}", h.show());
    let w = Wrap { inner: Num { v: 3 } };
    println!("{}", w.pick(h));
    let h2 = Holder { value: Num { v: 1 } };
    println!("{}", w.wide(h2));
}
