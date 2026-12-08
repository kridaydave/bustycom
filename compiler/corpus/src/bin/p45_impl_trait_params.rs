// `impl Trait` in parameter position: each written bar is an anonymous type
// parameter with that trait as its bound, so the caller infers it from the
// argument exactly as it infers a written one. The bars are exercised as a call
// bound (`impl FnOnce`, `impl FnMut`), as a trait bound (`impl Display`), beside
// written parameters in the same list, taking a reference, and with two of them
// in one signature.

use core::fmt::{self, Display};

struct Marker {
    n: i64,
}

impl Display for Marker {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let _ = write!(f, "marker:{}", self.n);
        core::fmt::Result::Ok(())
    }
}

struct Counter {
    n: i64,
}

// One anonymous parameter: a closure the callee calls once.
fn apply(f: impl FnOnce() -> i64) -> i64 {
    f()
}

// `FnMut`, so the callee can call it twice.
fn twice(mut f: impl FnMut() -> i64) -> i64 {
    f() + f()
}

// Two anonymous parameters, both bounds resolved.
fn describe_pair(first: impl Display, second: impl Display) -> String {
    format!("{}|{}", first, second)
}

// An anonymous parameter after a written one: the written list stays first, and
// the bar's parameter is appended to it.
fn show_all<T: Display>(count: i64, item: T, f: impl FnOnce(T) -> String) -> String {
    let text = f(item);
    format!("{} {}", count, text)
}

// A call bound whose signature takes a reference.
fn bump_with(counter: &mut Counter, f: impl FnOnce(&mut Counter) -> i64) -> i64 {
    f(counter)
}

// The bar is a parameter of this function and of nothing else: another function
// declares its own, with a different signature.
fn label(f: impl FnOnce() -> String) -> String {
    f()
}

fn main() {
    let captured = 3;
    println!("{}", apply(|| captured + 1));

    let mut step = 10;
    println!("{}", twice(|| {
        step = step + 2;
        step
    }));

    let m = Marker { n: 7 };
    let other = Marker { n: 8 };
    println!("{}", describe_pair(m, other));

    let m2 = Marker { n: 9 };
    println!("{}", show_all(2, m2, |item| format!("<{}>", item)));

    let mut counter = Counter { n: 4 };
    println!("{}", bump_with(&mut counter, |c| c.n + 1));
    // The counter is borrowed for the call only: it is readable afterwards.
    println!("{}", counter.n);

    println!("{}", label(|| format!("no{}", 1)));
}
