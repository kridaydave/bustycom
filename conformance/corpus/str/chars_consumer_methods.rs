// kind = "pass"
// stdout = "5\nSome('o')\nSome('é')\n(6, Some(6))\n(5, Some(5))\n"
// exit = 0
//
// The consumers rustc provides on `Iterator` — `count`, `last`, `nth`,
// `size_hint` — over the text iterators. This build's `Iterator` declares no
// provided method and refuses a trait method with a body, so each is an
// inherent method of the type, the shape `Bytes::len` already takes; the call a
// program writes is the same one.
//
// `count` is the one `proc-macro2`'s parser needs: `src/parse.rs:25` writes
// `_front.chars().count()`, and it read `no method named count found for struct
// Chars`. The rest are the same surface and answer the same walk.
//
// The last two lines are `Bytes::size_hint` over three bytes and then two: a
// byte iterator knows its remaining length exactly, so both bounds are it, where
// `Chars`' are one byte per scalar at best and a quarter of the byte count at
// worst.
// ---
fn main() {
    println!("{}", "héllo".chars().count());
    println!("{:?}", "héllo".chars().last());
    println!("{:?}", "héllo".chars().nth(1));
    let mut b = "héllo".bytes();
    println!("{:?}", b.size_hint());
    b.next();
    println!("{:?}", b.size_hint());
}
