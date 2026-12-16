// An enum with a unit, a struct and a payload variant, handled by match.
enum Message {
    Quit,
    Move { x: i32, y: i32 },
    Write(String),
}

fn handle(m: Message) -> String {
    match m {
        Message::Quit => String::from("quit"),
        Message::Move { x, y } => format!("{} {}", x, y),
        Message::Write(s) => s,
    }
}

fn main() {
    println!("{}", handle(Message::Quit));
    println!("{}", handle(Message::Move { x: 1, y: 2 }));
    println!("{}", handle(Message::Write(String::from("hi"))));
}
