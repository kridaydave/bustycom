// kind = "pass"
// stdout = "before 5\n"
// exit = 101
//
// An offset past the length is not a place to open a hole: rustc's `is_char_boundary`
// is false there, so `String::insert` panics with its assertion before any byte
// moves. The build must end the same way — status 101 with the line printed before
// the call — because an unchecked insert here writes past the buffer instead.
// ---
fn main() {
    let mut s = String::from("hello");
    println!("before {}", s.len());
    s.insert(10, 'x');
    println!("{}", s);
}
