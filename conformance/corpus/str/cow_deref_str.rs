// kind = "pass"
// stdout = "hello he orldly\nhello [orl] [worldly]\n7 5\nfalse 12\n"
// exit = 0
//
// `Cow<str>` dereferences to the `str` it holds: `&**c` is the `&str` rustc's
// `Deref` hands back with `Target` bound to `str`, and `(**c)[..n]` is a range of
// that text — the shape serde writes over a `Cow` field. Both halves answer the
// same view: `Cow::Borrowed` is the borrowed text, `Cow::Owned` the `String`'s
// own bytes. `Target` is the unsized `str`, so the star of the call's reference is
// the text place rather than a value read, and the range is taken of the view the
// call answers — the same two words a written `&str` is, narrowed.
// ---
use std::borrow::Cow;

fn view<'a>(c: &'a Cow<'a, str>) -> &'a str {
    &**c
}

fn head<'a>(c: &'a Cow<'a, str>, n: usize) -> &'a str {
    &(**c)[..n]
}

fn tail<'a>(c: &'a Cow<'a, str>) -> &'a str {
    &(**c)[1..]
}

fn whole<'a>(c: &'a Cow<'a, str>) -> &'a str {
    &(**c)[..]
}

fn inner<'a>(c: &'a Cow<'a, str>) -> &'a str {
    &(**c)[1..=3]
}

fn main() {
    let borrowed: Cow<str> = Cow::Borrowed("hello");
    let owned: Cow<str> = Cow::Owned(String::from("worldly"));
    println!("{} {} {}", view(&borrowed), head(&borrowed, 2), tail(&owned));
    println!("{} [{}] [{}]", whole(&borrowed), inner(&owned), whole(&owned));
    println!("{} {}", view(&owned).len(), borrowed.len());
    let left: &str = &*owned;
    let right: &str = &*borrowed;
    println!("{} {}", left == right, left.len() + right.len());
}
