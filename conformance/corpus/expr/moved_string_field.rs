// kind = "pass"
// stdout = "hello\nworld\n"
// exit = 0
//
// A `String` field moved out of a value: the same cut, and the two shapes a
// `Vec` field is moved in — `self` and a by-value parameter. Both were already
// clean before the cut existed, and a reader may not make them a refusal.
// ---
struct Held {
    text: String,
}

impl Held {
    fn into_text(self) -> String {
        self.text
    }
}

fn take(h: Held) -> String {
    h.text
}

fn main() {
    let a = Held { text: String::from("hello") };
    println!("{}", a.into_text());
    let b = Held { text: String::from("world") };
    println!("{}", take(b));
}
