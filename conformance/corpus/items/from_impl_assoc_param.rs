// kind = "pass"
// stdout = "one=3 two=2\nargs=2 first=2 middle=5\n"
// exit = 0
//
// `impl<I, T> From<I> for Args` with a bound `I: Iterator` whose `Item` is `T` and `T: Into<OsString>` —
// clap_lex's `RawArgs::from`, written through the type's path as `Args::from(iter)`.
//
// The associated-function spelling did not settle a parameter a bound pins by
// associated type: `I` bound to the argument's type and `T` never did, so the call
// ended on `E0282` and reported `T`'s bound against the `i32` fallback. The free
// function with the same bounds always worked, which is what made this one drift.
// ---
use std::ffi::OsString;

struct A2 {
    n: usize,
}

impl<T> From<T> for A2
where
    T: Iterator<Item = &'static str>,
{
    fn from(val: T) -> Self {
        let mut n = 0;
        for w in val {
            n = n + w.len();
        }
        A2 { n }
    }
}

struct Args {
    items: Vec<OsString>,
}

impl<I, T> From<I> for Args
where
    I: Iterator<Item = T>,
    T: Into<OsString>,
{
    fn from(val: I) -> Self {
        let mut items: Vec<OsString> = Vec::new();
        for x in val {
            items.push(x.into());
        }
        Args { items }
    }
}

fn main() {
    let words = vec!["ab", "c"];
    let a = A2::from(words.into_iter());
    let more = vec!["d", "ee"];
    let b = Args::from(more.into_iter());
    println!("one={} two={}", a.n, b.items.len());

    let third = vec!["ab", "cde"];
    let c = Args::from(third.into_iter());
    let mut total = 0;
    for item in &c.items {
        total = total + item.len();
    }
    println!("args={} first={} middle={}", c.items.len(), c.items[0].len(), total);
}
