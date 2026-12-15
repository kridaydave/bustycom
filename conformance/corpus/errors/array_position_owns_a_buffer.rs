// kind = "refuse"
// code = "BUSTY002"
// stdout = "true\n"
// exit = 0
//
// An array whose *position* owns a buffer: a comparison reads each position into a
// slot of its own, and that slot releases what it holds, so a `String` position is
// freed while the array still names it. Answering this program printed the right
// `true` and then read freed memory (`after !?`) before aborting with a double free.
//
// The recursion is gated on "would a copy of this position be a second owner", so
// `[&str; N]` (a borrow pair) and `[(u8, u8); N]` still compare and `[String; N]`
// refuses by name.
// ---
fn main() {
    let a = [String::from("a")];
    let b = [String::from("a")];
    println!("{}", a == b);
}
