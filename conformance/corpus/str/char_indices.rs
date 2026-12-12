// kind = "pass"
// stdout = "0 a\n1 é\n3 Σ\n5 b\nrest=\nx\nx\na\nb\nΣ\ntrue\nel\nbc\n"
// exit = 0
//
// `char_indices()` and `chars()` as values a caller walks itself: the byte
// index and scalar of each step over non-ASCII text, `as_str()` on the
// unconsumed remainder, a one-step `peekable()` whose `peek` caches by value,
// `char::from_u32` answering `Some` inside the scalar range and `None` in the
// surrogate gap, and a range slice of a `&str` — the remainder `as_str`
// returns is that slice, spelled by the floor.
// ---
fn main() {
    let mut it = "aéΣb".char_indices();
    while let Some((i, c)) = it.next() {
        println!("{} {}", i, c);
    }
    println!("rest={}", it.as_str());
    let mut pk = "xy".chars().peekable();
    println!("{}", pk.peek().unwrap());
    println!("{}", pk.next().unwrap());
    for c in "ab".chars() {
        println!("{}", c);
    }
    println!("{}", char::from_u32(0x3A3).unwrap());
    println!("{}", char::from_u32(0xD800).is_none());
    let s = "hello";
    println!("{}", &s[1..3]);
    let t: &str = "abc";
    println!("{}", &t[1..]);
}
