// kind = "pass"
// stdout = "first ok\n[   42|3.14|ab]\nsecond ok [n=7]\nthird refused\nfourth refused\n"
// exit = 0
//
// `&mut T` where `&mut dyn Trait` is wanted. A `String` is this build's own
// builtin — `Ty::String`, no `DefId` — so the unsizing coercion had no arm for
// it and the vtable had no key: `write!(&mut s, …)` was `E0308 expected `&mut
// dyn Write`, found `&mut String``. The coercion is keyed by the borrow's
// pointee now, the table's `concrete` is that pointee rather than a def, and a
// place borrow answered by a trait-object position goes through the coercion
// instead of unifying with it.
//
// The four shapes pinned here are the whole of what a crate does with it: build
// text into a `String` with width, a precision and an inline named argument;
// hand `&mut s` to a `&mut dyn fmt::Write` parameter; write `!` through that
// parameter, which is one dyn `write_fmt` dispatch; and read the `Result` back,
// which is `Err` exactly when the sink refused — rustc's answer, from the
// sink's own method. The concrete-sink spelling answers `Err` too, so a caller
// that branches on the value is told the truth whichever spelling it wrote.
//
// One divergence is unchanged and deliberate, and it is why no decorator that
// brackets each `write_str` is pinned here: this build's `Arguments` is one
// string per placeholder run, so such a sink sees one call where rustc makes
// two (`<n=3>` against rustc's `<n=><3>`). A caller that checks `is_ok` never
// reads the difference.
// ---
use core::fmt::{self, Write};

struct Refuse;

impl Write for Refuse {
    fn write_str(&mut self, _s: &str) -> fmt::Result {
        fmt::Result::Err(fmt::Error)
    }
}

fn describe(w: &mut dyn fmt::Write, n: i64) -> fmt::Result {
    write!(w, "n={}", n)
}

fn main() {
    let mut s = String::new();
    let count = 42;
    let name = "ab";
    let first = write!(&mut s, "[{:>5}|{:.2}|{name}]", count, 3.14159);
    match first {
        Ok(_) => println!("first ok"),
        Err(_) => println!("first err"),
    }
    println!("{}", s.as_str());
    let mut t = String::new();
    let second = describe(&mut t, 7);
    match second {
        Ok(_) => println!("second ok [{}]", t.as_str()),
        Err(_) => println!("second err"),
    }
    let mut bad = Refuse;
    let third = describe(&mut bad, 9);
    match third {
        Ok(_) => println!("third ok"),
        Err(_) => println!("third refused"),
    }
    let mut sink = Refuse;
    let fourth = write!(&mut sink, "x{}", 1);
    match fourth {
        Ok(_) => println!("fourth ok"),
        Err(_) => println!("fourth refused"),
    }
}
