// kind = "pass"
// stdout = "raw 3\noriginal raw\n2 bc\nm\nnone\nempty\n"
// exit = 0
//
// `#[derive(Clone)]` on an enum whose payload owns a buffer, which is
// clap_builder's `#[derive(Clone, Debug)] pub(crate) enum Message { Raw(String),
// Formatted(StyledStr) }` at `error/mod.rs:856`.
//
// The derive bound the variant's payload through `&self` as a reference and then
// copied it, so only a `Copy` payload could be cloned: a `String`, a `Vec` and an
// `Option` were refused by name even though the *struct* path had already cloned
// the same types for a field. The payload is `&payload` where a field is a place,
// so the text reads as its view through the borrow and a container is cloned from
// the place behind it — the shapes `clone_value` already answers.
//
// The `original` line is the control: the clone copies the buffer rather than
// taking it, so the value it came from still prints afterwards.
// ---
#[derive(Clone)]
enum Message {
    Raw(String),
    Words(Vec<String>),
    Maybe(Option<String>),
    Empty,
}

fn main() {
    let raw = Message::Raw(String::from("raw"));
    match raw.clone() {
        Message::Raw(s) => println!("{} {}", s, s.len()),
        _ => println!("other"),
    }
    match raw {
        Message::Raw(s) => println!("original {}", s),
        _ => println!("other"),
    }
    let words = Message::Words(vec![String::from("a"), String::from("bc")]);
    match words.clone() {
        Message::Words(w) => println!("{} {}", w.len(), w[1]),
        _ => println!("other"),
    }
    let maybe = Message::Maybe(Some(String::from("m")));
    match maybe.clone() {
        Message::Maybe(Some(s)) => println!("{}", s),
        Message::Maybe(None) => println!("none"),
        _ => println!("other"),
    }
    let none = Message::Maybe(None);
    match none.clone() {
        Message::Maybe(Some(_)) => println!("some"),
        Message::Maybe(None) => println!("none"),
        _ => println!("other"),
    }
    match Message::Empty.clone() {
        Message::Empty => println!("empty"),
        _ => println!("other"),
    }
}
