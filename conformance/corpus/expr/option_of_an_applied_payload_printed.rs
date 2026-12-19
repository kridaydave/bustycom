// kind = "pass"
// stdout = "Some(Pair { a: 1, b: 2 })\n4\n[Pair { a: 5, b: 6 }] true\n"
// exit = 0
//
// An `Option` of an applied payload, **printed**: the shape #1534 made
// constructible, carried through `{:?}`. A container writes its element through
// the element's own `Debug`, and a derived `Debug` for `Pair<T>` is one generic
// impl, so the body that runs is the *instantiation* the element names — minted
// where the checker asks whether the element prints at all, not named from the
// template, whose symbol is emitted for nobody.
//
// This row exists because the gate read `0 failed` while the shape was an
// `undefined reference to busty_…` at link: no case printed an `Option` of a
// struct with a generic argument, so nothing named the hole. Both containers are
// here — `Some(..)` and a `Vec` — because they reach the element writer by two
// different roads and only the second was exercised by an existing row.
//
// The first line is the payload built by a literal and printed; the second takes
// a field out of it (a payload that lost its instantiation prints a different
// number); the third prints a `Vec` of the same instantiation beside an `is_some`
// so a writer that dropped the payload still prints `true` and is caught by the
// list instead.
// ---
#[derive(Debug)]
struct Pair<T> {
    a: T,
    b: T,
}

fn main() {
    let whole = Pair { a: 1u64, b: 2u64 };
    println!("{:?}", Some(whole));
    let lit = Some(Pair { a: 3u64, b: 4u64 });
    println!("{:?}", lit.map(|p| p.b).unwrap_or(0));
    let v: Vec<Pair<u64>> = vec![Pair { a: 5u64, b: 6u64 }];
    println!("{:?} {:?}", v, Some(Pair { a: 7u64, b: 8u64 }).is_some());
}
