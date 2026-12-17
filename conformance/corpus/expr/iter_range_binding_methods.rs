// kind = "pass"
// stdout = "10\n120\n7\n[1, 4, 9, 16]\n12\n0\n1\n14\n4\n"
// exit = 0
//
// A range held in an annotated binding answers `Iterator`'s own names: rustc's
// `Range<i64>` is an `Iterator`, so `sum`, `product`, `count`, the adapters and an
// explicit `into_iter` all apply to a binding exactly as they apply to the range
// written at the receiver (`(1..5).sum()`), which already worked. Until this case
// every one of them was `E0599` on the binding, because the range reached the
// method lookup as a struct and no impl of the trait is declared for it here.
//
// The walk reads the binding's own `start` and `end` fields, so the values are the
// range's: an empty range counts 0 and multiplies to the seed 1, and an `i64` sum
// stays `i64` while the `u8` one stays `[u8]`'s width. `into_iter` answers the
// endpoints the counter walks, which is what `for n in walked.into_iter()` reads.
//
// rustc's `Range` is not `Copy` and every one of these takes `self`, so each name
// here is given its own binding: a second use of one binding is E0382, as it is
// under rustc.
// ---
fn main() {
    let one: std::ops::Range<i64> = 1..5;
    println!("{}", one.sum::<i64>());
    let many: std::ops::Range<i64> = 1..6;
    println!("{}", many.product::<i64>());
    let sized: std::ops::Range<i64> = 2..9;
    println!("{}", sized.count());
    let doubled: std::ops::Range<i64> = 1..5;
    let squares: Vec<i64> = doubled.map(|n| n * n).collect();
    println!("{:?}", squares);
    let walked: std::ops::Range<i64> = 3..6;
    let mut seen = 0;
    for n in walked.into_iter() {
        seen += n;
    }
    println!("{}", seen);
    let empty: std::ops::Range<i64> = 4..4;
    println!("{}", empty.count());
    let nothing: std::ops::Range<i64> = 4..4;
    println!("{}", nothing.product::<i64>());
    let bytes: std::ops::Range<u8> = 2u8..6;
    println!("{}", bytes.sum::<u8>());
    let odds: std::ops::Range<i64> = 1..10;
    println!("{}", odds.filter(|n| n % 2 == 0).count());
}
