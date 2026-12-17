// The two edges of `lines()` that a split on `'\n'` gets wrong, and the range
// `get` a string answers beside its slice.
//
// rustc's `Lines` drops a `'\r'` only from a line a `'\n'` ended, so `"x\r"` is
// one line `"x\r"` — not `"x"` — and nothing is answered after a final
// separator, so `"a\n"` is one line and `""` is none. `str::get` with a range is
// the checked form of `&s[range]`, on a `String` as well as on a `&str`.
fn main() {
    println!("{:?}", "".lines().collect::<Vec<_>>());
    println!("{:?}", "\n".lines().collect::<Vec<_>>());
    println!("{:?}", "a\n\n".lines().collect::<Vec<_>>());
    println!("{:?}", "a\r\nb\r\n".lines().collect::<Vec<_>>());
    println!("{:?}", "x\r".lines().collect::<Vec<_>>());
    println!("{:?}", "one\r\ntwo".lines().collect::<Vec<_>>());
    let owned = String::from("p\nq");
    println!("{} {:?}", owned.lines().count(), owned.lines().nth(1));
    println!("{:?}", owned.get(1..3));
    println!("{:?}", owned.get(3..1));
    let text: &str = "world";
    println!("{:?} {:?}", text.get(1..3), text.get(2..));
    println!("[{}]", &owned[1..2]);
}
