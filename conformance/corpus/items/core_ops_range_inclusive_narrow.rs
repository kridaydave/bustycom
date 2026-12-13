// kind = "pass"
// stdout = "true false false true\ntrue false -3\n"
// exit = 0
//
// The same value at a narrow width and through a signature: a
// `RangeInclusive<u8>` passed as `&RangeInclusive<u8>` and asked about its top
// byte, an inverted range (empty, so nothing is contained), and the signed case
// on `i64`. The element is what the range's `PartialOrd` compares, so a width the
// program names is a width both compilers compare in.
// ---
use core::ops::RangeInclusive;

fn holds(r: &RangeInclusive<u8>, v: u8) -> bool {
    r.contains(&v)
}

fn main() {
    let r: RangeInclusive<u8> = 250..=255;
    println!("{} {} {} {}", holds(&r, 255), holds(&r, 249), r.is_empty(), (5..=1).is_empty());
    let neg: RangeInclusive<i64> = -3..=-1;
    println!("{} {} {}", neg.contains(&-2), neg.contains(&0), neg.start());
}
