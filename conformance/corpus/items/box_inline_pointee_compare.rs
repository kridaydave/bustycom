// kind = "pass"
// stdout = "true true true\nfalse true true\nfalse true true\nfalse true true\ntrue false true\n"
// exit = 0
//
// A box compares its pointee, for every spelling of a box and not only for the
// `Box<T>` rows: `Box<str>` carries its pointee inline (`Ty::BoxStr`, no store
// row names `str` as a value), and so do `Box<[T]>` and `Box<dyn T>`. The
// comparison arm read a pointee from a store row alone, so a pair of these had
// no arm at all and refused `E0277` on a program rustc runs.
//
// The shape is serde_core's `de/value.rs`: `type ErrorImpl = Box<str>`,
// `#[derive(Clone, PartialEq)] struct Error { err: ErrorImpl }`. The derive
// compares a field whose type it reads as a name — `&self.err != &other.err` —
// and a pair of references to a `Box<str>` is the shape that had no answer. The
// same derive over a field typed `Box<str>` outright works here and always has,
// because the derive walks a `Box<…>` spelling as a container; that is why the
// alias is the case and not the plain field.
//
// Each line differs from rustc's answer if the rule is narrowed: the first four
// lines are the box's text, read through the two words the box owns, and a
// comparison of the boxes' addresses would answer `false` on the equal pairs. A
// rule keyed to `Ty::Box` alone answers `E0277` on every line but the fifth.
//
// `Box<[T]>` is the other inline spelling and is not here: its deref names the
// elements, not the two-word view a slice comparison reads, so a pair of them
// compared the first bytes of the data and answered `&p == &p2` false over two
// boxes holding the same bytes. That shape refuses by name until a read of the
// boxed slice exists.
// ---
type Impl = Box<str>;

#[derive(PartialEq)]
struct Error {
    err: Impl,
}

#[derive(PartialEq)]
struct Line {
    text: Impl,
    tag: i64,
}

fn main() {
    let a: Box<str> = Box::from("alpha");
    let b: Box<str> = Box::from("beta");
    let a2: Box<str> = Box::from("alpha");
    println!("{} {} {}", &a == &a2, &a != &b, a == a2);
    println!("{} {} {}", a == b, a < b, &a < &b);

    let e = Error { err: Box::from("boom") };
    let f = Error { err: Box::from("bang") };
    let g = Error { err: Box::from("boom") };
    println!("{} {} {}", e == f, e == g, e != f);

    let h = Line { text: Box::from("x"), tag: 1 };
    let i = Line { text: Box::from("x"), tag: 2 };
    let j = Line { text: Box::from("x"), tag: 1 };
    println!("{} {} {}", h == i, h == j, h != i);

    let n: Box<i64> = Box::new(7);
    let m: Box<i64> = Box::new(7);
    let o: Box<i64> = Box::new(8);
    println!("{} {} {}", &n == &m, &n == &o, &n != &o);
}
