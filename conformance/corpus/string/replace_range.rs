// kind = "pass"
// stdout = "[héLLo] 6\n[world]\n[heyello]\n[a - c]\n[x0123456789]\n[Jllo]\n[opened]\n"
// exit = 0
//
// `String::replace_range(range, t)`: the bytes the range covers taken out and
// the `&str`'s written where they were, for each shape rustc's `RangeBounds`
// takes — `a..b`, `..`, `a..a`, `a..=b`, `a..`, `..b` — and a hole this build
// has to grow the buffer for. The last line is a `String::new()` receiver,
// whose buffer is the null pointer until the replacement gives it one.
// ---
fn main() {
    let mut s = String::from("h\u{e9}llo");
    s.replace_range(3..5, "LL");
    println!("[{}] {}", s, s.len());
    let mut t = String::from("hello");
    t.replace_range(.., "world");
    println!("[{}]", t);
    let mut u = String::from("hello");
    u.replace_range(1..1, "ey");
    println!("[{}]", u);
    let mut v = String::from("a b c");
    v.replace_range(2..=2, "-");
    println!("[{}]", v);
    let mut w = String::from("xy");
    w.replace_range(1.., "0123456789");
    println!("[{}]", w);
    let mut x = String::from("hello");
    x.replace_range(..2, "J");
    println!("[{}]", x);
    let mut y = String::new();
    y.replace_range(0..0, "opened");
    println!("[{}]", y);
}
