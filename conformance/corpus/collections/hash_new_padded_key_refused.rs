// kind = "refuse"
// code = "BUSTY002"
// phrase = "a `HashMap` keyed by `P`"
// stdout = "1\n"
// exit = 0
// ---
// A table built with no annotation whose key settles on a struct with padding
// (`u8` beside `u64`). rustc accepts it — the derives give `Hash` and `Eq` — and
// this build refuses it because the table compares the key's *bytes*, and two equal
// values can hold different padding bytes, so the table would keep two entries for
// one key: a wrong table rather than a missing one.
//
// The key here is a type of this crate's own, which is the shape that has no
// answer at the constructor and therefore the shape this seam exists for.
//
// `stdout` is what rustc prints, kept for the day a byte-shaped-or-derived rule
// reaches a padded key.
// ---
use std::collections::HashMap;

#[derive(PartialEq, Eq, Hash)]
struct P {
    a: u8,
    b: u64,
}

fn main() {
    let mut m = HashMap::new();
    m.insert(P { a: 1, b: 2 }, 1u32);
    println!("{}", m.len());
}
