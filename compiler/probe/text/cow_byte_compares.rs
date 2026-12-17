// A `Cow<[u8]>` compared with another and with the `&[u8]` it views.
//
// rustc's two impls for the byte form — `PartialEq<Cow<[u8]>> for Cow<[u8]>` and
// `PartialEq<&[u8]> for Cow<[u8]>` — over equal, unequal, prefix, empty and
// offset runs, through a call boundary (a `Cow` by value and behind a `&`), and
// against a `&mut [u8]`, which rustc's table also has. Every row is a value the
// two compilers must agree on.
use std::borrow::Cow;

fn same(a: Cow<[u8]>, b: Cow<[u8]>) -> bool {
    a == b
}

fn matches(c: &Cow<[u8]>, run: &mut [u8]) -> bool {
    *c == run
}

fn main() {
    let hi: Cow<[u8]> = Cow::Borrowed(b"hi");
    let same_hi: Cow<[u8]> = Cow::Borrowed(b"hi");
    let other: Cow<[u8]> = Cow::Borrowed(b"ho");
    let empty: Cow<[u8]> = Cow::Borrowed(b"");
    let hello = b"hello";
    let part: Cow<[u8]> = Cow::Borrowed(&hello[1..3]);
    let el: Cow<[u8]> = Cow::Borrowed(b"el");
    let mut buf = [104u8, 105];
    let run: &[u8] = &buf;
    let middle: &[u8] = &hello[1..3];

    println!("{} {} {}", hi == same_hi, hi == other, hi != other);
    println!("{} {} {}", hi == empty, empty == empty, part == el);
    println!("{} {}", hi == run, hi != empty);
    println!("{} {}", same(hi.clone(), same_hi.clone()), same(hi.clone(), other.clone()));
    println!("{}", matches(&hi, &mut buf));
    println!("{}", el == middle);
}
