// kind = "pass"
// stdout = "to a boxed str\n"
// exit = 0
//
// `String::into_boxed_str(self) -> Box<str>`: rustc's `error.rs:503`
// `ErrorCode::Message(msg.into_boxed_str())`, the first std method `serde_json`
// reaches that this build did not have. The buffer is handed to the box rather
// than copied — the box's pair is the string's live length beside the block the
// string already owned, and the string's three words are emptied in the same step
// so one block has one owner. `Box<str>` prints through `Display` as its text.
// ---
fn main() {
    let text = String::from("to a boxed str");
    let boxed = text.into_boxed_str();
    println!("{}", boxed);
}
