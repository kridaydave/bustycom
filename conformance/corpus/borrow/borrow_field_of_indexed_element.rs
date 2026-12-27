// kind = "pass"
// stdout = "5\n"
// exit = 0
//
// `&self.messages[0].message`: a field of an indexed element is borrowed where
// it lies in the sequence's allocation, not read into a temporary first. syn
// writes `formatter.write_str(&self.messages[0].message)`.
// ---
struct M {
    message: String,
}

struct E {
    messages: Vec<M>,
}

fn first(e: &E) -> usize {
    let text: &String = &e.messages[0].message;
    text.len()
}

fn main() {
    let e = E { messages: vec![M { message: String::from("hello") }] };
    println!("{}", first(&e));
}
