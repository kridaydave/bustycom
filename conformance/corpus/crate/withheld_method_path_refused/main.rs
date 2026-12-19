// kind = "refuse"
// code = "BUSTY002"
// phrase = "exports `Buffer::format`, which is a generic item whose side body file carries no body for it"
// stdout = ""
// exit = 0
//
// The path form of `withheld_method_refused`: `Buffer::format(&mut b, 1.0f64)` names
// the same withheld method without a `.` receiver, and it read as
// `E0599 no function or associated item named `format` found for struct `Buffer`` —
// the other half of the same false statement, reached by a different lookup.
//
// Both positions are rows because both were wrong: a call written as a method and a
// call written as a path are two arms in `busty-typeck`, and a fix in one leaves the
// other answering E0599.
// ---
fn main() {
    let mut buffer = helper::Buffer::new();
    let _ = helper::Buffer::format(&mut buffer, 1.0f64);
}
