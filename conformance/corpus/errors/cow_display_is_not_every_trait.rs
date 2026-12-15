// kind = "error"
// code = "E0277"
//
// The other half of `str/cow_display_bound.rs`: what the checker answers for a
// `Cow` is `Display` (and `Debug`) over a text payload, not "a `Cow` satisfies
// whatever trait is asked of it". A `Cow<str>` owns a `String` in one variant, so
// rustc refuses `Copy`, and a rule written to settle a bound must not carry the
// rest of the trait list with it.
// ---
use std::borrow::Cow;

fn need<T: Copy>(value: T) {
    let _ = value;
}

fn main() {
    let c: Cow<str> = Cow::Borrowed("hi");
    need(c);
}
