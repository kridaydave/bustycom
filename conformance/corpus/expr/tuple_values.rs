// kind = "pass"
// stdout = "(1, 2, 3) 1 3\n(1, 2, 3) (1, 2, 3)\n34028236692093846346 3374607431768211455\n12345678901 2345678901234567890\n34028236692093846346 3374607431768211455\ntrue false\n"
// exit = 0
//
// Tuples as values: construction, `.0` field access, a multi-value return read
// back through its fields, a tuple in a struct field and in a `Vec`, and `Copy`,
// `Clone`, `Debug` and `PartialEq` on a tuple of types that have them.
// ---
struct Split {
    pair: (u128, u64),
}

fn split(n: u128) -> (u128, u64) {
    let divisor = 10_000_000_000_000_000_000u64;
    (n / divisor as u128, (n % divisor as u128) as u64)
}

fn main() {
    let pair = (1u8, 2u8, 3u8);
    println!("{:?} {} {}", pair, pair.0, pair.2);
    let copy = pair;
    println!("{:?} {:?}", pair, copy.clone());
    let wide = split(u128::MAX);
    println!("{} {}", wide.0, wide.1);
    let held = Split { pair: split(123456789012345678901234567890u128) };
    println!("{} {}", held.pair.0, held.pair.1);
    let mut rows: Vec<(u128, u64)> = Vec::new();
    rows.push(split(0));
    rows.push(split(u128::MAX));
    println!("{} {}", rows[1].0, rows[1].1);
    println!("{} {}", pair == (1u8, 2u8, 3u8), pair == (1u8, 2u8, 4u8));
}
