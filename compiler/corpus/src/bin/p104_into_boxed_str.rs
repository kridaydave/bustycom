// `String::into_boxed_str(self) -> Box<str>`: the buffer is handed to the box
// rather than copied — the pair is the string's live length beside the block the
// string already owned, and the string's three words are emptied in the same step
// so the block has one owner. `serde_json`'s `error.rs:503`
// `ErrorCode::Message(msg.into_boxed_str())` is the call this answers. The length,
// the text, the deref to `&str`, and the receiver being a temporary rather than a
// binding are each read.
fn main() {
    let text = String::from("to a boxed str");
    let boxed = text.into_boxed_str();
    println!("{} {}", boxed.len(), boxed);
    let view: &str = &boxed;
    println!("{}", view);
    let from_temporary = String::from("temporary").into_boxed_str();
    println!("{}", from_temporary);
}
