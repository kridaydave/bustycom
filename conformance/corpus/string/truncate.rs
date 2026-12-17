// kind = "pass"
// stdout = "[hé] 3\n[] 0\n[hello] 5\n[héllo]\n"
// exit = 0
//
// `String::truncate(new_len)`: rustc's body is `if new_len <= self.len()`
// around an `assert!(is_char_boundary(new_len))`, so a length past the end cuts
// nothing at all and a length inside a scalar ends the process. The last line
// is anyhow's `backtrace.truncate(backtrace.trim_end().len())` shape: the
// length is read from the string the call is about to write.
// ---
fn main() {
    let mut s = String::from("h\u{e9}llo");
    s.truncate(3);
    println!("[{}] {}", s, s.len());
    s.truncate(0);
    println!("[{}] {}", s, s.len());
    let mut t = String::from("hello");
    t.truncate(100);
    println!("[{}] {}", t, t.len());
    let mut u = String::from("h\u{e9}llo");
    u.truncate(u.trim_end().len());
    println!("[{}]", u);
}
