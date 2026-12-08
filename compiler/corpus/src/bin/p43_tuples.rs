//! Tuples as values: the shape every 128-bit division route returns.
//!
//! Construction, field access, a multi-value return read back through its
//! fields, a tuple in a struct field and in a `Vec`, a tuple of a derived type
//! compared and printed, and the four traits a tuple of types with them has:
//! `Copy`, `Clone`, `Debug` and `PartialEq`.

#[derive(Debug, PartialEq, Clone, Copy)]
struct Point {
    x: i32,
    y: i32,
}

struct Holder {
    parts: (u128, u64),
    tag: u8,
}

fn split(n: u128) -> (u128, u64) {
    let divisor = 10_000_000_000_000_000_000u64;
    (n / divisor as u128, (n % divisor as u128) as u64)
}

fn swap(pair: (i32, i32)) -> (i32, i32) {
    (pair.1, pair.0)
}

fn main() {
    let pair = (1u8, 2u8, 3u8);
    println!("{:?}", pair);
    println!("{} {} {}", pair.0, pair.1, pair.2);
    let copy = pair;
    println!("{:?} {:?}", pair, copy.clone());

    let wide = split(u128::MAX);
    println!("{} {}", wide.0, wide.1);
    let swapped = swap((10, 20));
    println!("{} {}", swapped.0, swapped.1);

    let holder = Holder { parts: (5u128, 6u64), tag: 9 };
    println!("{} {} {}", holder.parts.0, holder.parts.1, holder.tag);

    let mut pairs: Vec<(u128, u64)> = Vec::new();
    pairs.push((1u128, 2u64));
    pairs.push((3u128, 4u64));
    println!("{} {} {}", pairs[1].0, pairs[1].1, pairs.len());

    let point = Point { x: 1, y: 2 };
    let same = Point { x: 1, y: 2 };
    println!("{} {}", (point, 5i32) == (same, 5i32), (point, 6i32) == (same, 5i32));
    println!("{:?}", (point, "label"));
    let held = (point, "label");
    println!("{} {}", held.0.x, held.1);

    let unit = ();
    println!("{:?}", unit);
    let single = (7u8,);
    println!("{:?} {}", single, single.0);
}
