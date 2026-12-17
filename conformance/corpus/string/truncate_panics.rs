// kind = "pass"
// stdout = "before 6\n"
// exit = 101
//
// A length inside a scalar is not a place to cut: rustc's `is_char_boundary`
// is false there, so `String::truncate` panics with the assertion that names
// its own argument and writes nothing. The build must end the same way —
// status 101 with the line printed before the call — because a truncate that
// cut here would leave the buffer holding half a character.
// ---
fn main() {
    let mut s = String::from("h\u{e9}llo");
    println!("before {}", s.len());
    s.truncate(2);
    println!("after [{}]", s);
}
