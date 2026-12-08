// kind = "pass"
// stdout = "hello 5 false\ntrue\n11 11\n5 hi!\u00e9\n"
// exit = 0
//
// `String` over the same allocator a `Vec` uses: `new` allocates nothing, `from` copies a `&str`, `push_str` and `push` grow the buffer, and `len`, `is_empty`, `as_str`, `as_bytes` and `Display` read what is in it.
// ---
fn main() {
    let mut s = String::from("hello");
    println!("{} {} {}", s.as_str(), s.len(), s.is_empty());
    let e = String::new();
    println!("{}{}", e.as_str(), e.is_empty());
    s.push_str(" there");
    println!("{} {}", s.len(), s.as_bytes().len());
    let mut t = String::from("hi");
    t.push('!');
    t.push('é');
    println!("{} {}", t.len(), t);
}
