// kind = "pass"
// stdout = "[20, 40, 60]\n60\nSome(30)\n[10, 30]\n[10, 20, 30]\n60\n(0, 10) (1, 20) (2, 30)\n[97, 98, 99]\n"
// exit = 0
//
// The item of a chain over a borrowed sequence is `&T`, which is rustc's answer
// for `iter()`: `v.iter().enumerate()` is `(usize, &i64)`, `last()` is
// `Option<&i64>`, and `collect::<Vec<&i64>>()` is a vector of addresses.
//
// It is a correctness unit rather than a convenience. A chain that answered the
// value where rustc answers a reference compiles — and hands out a copy where the
// program wrote a borrow, so `*x` fails a line later at E0614 pointing at the
// wrong statement, and `let kept: Vec<&i64> = v.iter().filter(..).collect()` is
// `Vec<i64>` collected into a `Vec<&i64>`. Every row below is a place the answer
// is read: arithmetic through the item, `sum`'s `Sum<&i64>`, `last`'s option,
// `filter`'s predicate, `copied`, a `for` head's `*x`, and the pair `enumerate`
// builds.
//
// The same rule for a slice, an array, a `&Vec<T>` and a `&[T; N]` — and a
// sequence taken by value (`v.into_iter()`, `arr.into_iter()`) still hands `T`,
// because the loop owns the buffer it reads.
// ---
fn main() {
    let v: Vec<i64> = vec![10, 20, 30];

    // The item is `&i64`, so `x * 2` is the reference's operator and the answer is
    // the number's own type.
    let doubled: Vec<i64> = v.iter().map(|x| x * 2).collect();
    println!("{:?}", doubled);

    // `Sum<&i64> for i64` exists in std, so the sum is the numbers and not the
    // addresses.
    println!("{}", v.iter().sum::<i64>());

    // `last()` answers `Option<&T>`.
    let last: Option<&i64> = v.iter().last();
    println!("{:?}", last);

    // A predicate takes the reference, and the number behind it is what it tests.
    // rustc hands a predicate `&&Item`, which is `&&i64` here; this build hands the
    // item itself, so the predicate reads it through one reference rather than two —
    // `*x` rather than `**x`, and the double-reference parameter that would spell
    // rustc's shape is a closure type the fast parser does not read yet.
    let kept: Vec<&i64> = v.iter().filter(|x| *x % 20 != 0).collect();
    println!("{:?}", kept);

    // `copied` is the step that takes the value out of the item.
    let copied: Vec<i64> = v.iter().copied().collect();
    println!("{:?}", copied);

    // A `for` head binds the item, which is a reference: `*x` reads through it.
    let mut total = 0i64;
    for x in v.iter() {
        total += *x;
    }
    println!("{}", total);

    let enumerated: Vec<(usize, &i64)> = v.iter().enumerate().collect();
    print!("{:?} {:?} {:?}\n", enumerated[0], enumerated[1], enumerated[2]);

    // The same rule over an array and over a `&[T]`: `&u8` items collected as
    // addresses, printed as the bytes they name.
    let needle: [u8; 3] = [97, 98, 99];
    let bytes: Vec<&u8> = needle.iter().collect();
    println!("{:?}", bytes);
}
