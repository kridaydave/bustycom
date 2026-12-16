// kind = "pass"
// stdout = "Raw(\"hi\")\nWords([1, 2, 3])\nMaybe(Some(\"s\"))\nMaybe(None)\nPair(7, \"z\")\nInner(Named { n: 5 })\nRaw(\"still here\")\nRaw(\"still here\")\n"
// exit = 0
//
// The `Debug` half of the same clap_builder wall (`error/mod.rs:856`): the enum
// path refused every payload a `Copy` match could not carry, so a `Raw(String)`
// variant was refused before the printer ever looked at it, while the struct path
// printed the same types for a field.
//
// The variant's walk now asks the same question the struct's does — `debug_check`
// over the field — and prints the payload through the `&payload` the pattern bound,
// which is what the struct's field path already does. `Maybe(Option<String>)` is
// the second half of that: the option is borrowed before it is matched, because
// matching a borrowed field by value is a move out of a borrow (`E0507`) for every
// payload that is not `Copy`.
//
// The last two lines print one value twice: `{:?}` reads the payload, it does not
// consume it.
// ---
#[derive(Debug)]
struct Named {
    n: u32,
}

#[derive(Debug)]
enum Message {
    Raw(String),
    Words(Vec<u32>),
    Maybe(Option<String>),
    Pair(u8, &'static str),
    Inner(Named),
}

fn main() {
    println!("{:?}", Message::Raw(String::from("hi")));
    println!("{:?}", Message::Words(vec![1, 2, 3]));
    println!("{:?}", Message::Maybe(Some(String::from("s"))));
    println!("{:?}", Message::Maybe(None));
    println!("{:?}", Message::Pair(7, "z"));
    println!("{:?}", Message::Inner(Named { n: 5 }));
    let held = Message::Raw(String::from("still here"));
    println!("{:?}", held);
    println!("{:?}", held);
}
