// kind = "pass"
// stdout = "Some(7) None\nSome(7) None\nSome(10) None\nSome(11) None\nSome((4, 5))\n7\n"
// exit = 0
//
// TLDR: `Option<&T>` is one type whichever spelling writes it, and `{:?}` reads
// its payload through the address for *every* element width.
//
// The borrowed option is the tag-beside-address shape: `{ i1, ptr }`. Its Debug
// used to read the payload into a slot sized by the *element*, so the same type
// was laid out two ways — an eight-byte address stored into a one-byte (`u8`) or
// four-byte (`i32`) slot was a hard `BUSTY001`, and `i64` passed only because the
// element happened to be pointer-wide. Every width is here, one per line, beside
// an annotation written with the imported spelling, a value from `Some(&n)`, a
// function that takes one and returns it, and a `match` over the result, so no
// width can be green alone again.
// ---
use std::option::Option;

fn echo(v: Option<&i32>) -> Option<&i32> {
    v
}

fn main() {
    let n = 7i32;
    let a: Option<&i32> = Some(&n);
    println!("{:?} {:?}", echo(a), echo(None));
    let bytes: Vec<u8> = vec![7, 8];
    let words: Vec<i32> = vec![9, 10];
    let wide: Vec<i64> = vec![11, 12];
    println!("{:?} {:?}", bytes.get(0), bytes.get(2));
    println!("{:?} {:?}", words.get(1), words.get(2));
    println!("{:?} {:?}", wide.get(0), wide.get(2));
    let pairs: Vec<(u8, u8)> = vec![(4, 5)];
    println!("{:?}", pairs.get(0));
    match echo(a) {
        Some(p) => println!("{}", *p),
        None => println!("none"),
    }
}
