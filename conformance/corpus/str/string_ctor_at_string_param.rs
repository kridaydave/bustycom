// kind = "pass"
// stdout = "2 from 3\n"
// exit = 0
// notes = "The positive control for the `String` constructors: at a `String` parameter, and behind `fs::write`'s `AsRef<[u8]>` position, both constructors are what rustc takes."
// ---
//
// The refusal rows beside this one say a `String` constructor is not an `i64`.
// This one says it is still a `String` where a `String` is declared, so a fix
// cannot be "refuse the constructor everywhere": `String::from` at a `String`
// parameter and at `fs::write`'s `contents` both work.
use std::fs::write;

fn measure(text: String) -> usize {
    text.len()
}

fn main() {
    let text = String::from("ab");
    let empty = String::new();
    let _ = write("conformance-string-ctor-out.txt", String::from("abc"));
    println!("{} from {}", measure(text), empty.len() + 3);
}
