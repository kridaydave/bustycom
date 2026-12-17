// kind = "pass"
// stdout = "before 6\n"
// exit = 101
//
// An end inside a scalar: rustc's `replace_range` asserts a character boundary
// at each end after `slice::range` has checked them against the length, so the
// program ends with `end of range should be a character boundary` and no byte
// moves. The build must end the same way, because a splice here would cut a
// character in half and leave text no `str` method may look at.
// ---
fn main() {
    let mut s = String::from("h\u{e9}llo");
    println!("before {}", s.len());
    s.replace_range(0..2, "x");
    println!("after [{}]", s);
}
