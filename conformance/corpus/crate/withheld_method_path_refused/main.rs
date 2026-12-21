// kind = "pass"
// stdout = ""
// exit = 0
//
// The path form of `withheld_method_refused`: `Buffer::format(&mut b, 1.0f64)` runs
// the same carried body without a `.` receiver. Both positions are rows because both
// were wrong in the same way — a call written as a method and a call written as a
// path are two arms in `busty-typeck`, and a fix in one leaves the other refusing.
// ---
fn main() {
    let mut buffer = helper::Buffer::new();
    let _ = helper::Buffer::format(&mut buffer, 1.0f64);
}
