// A negative literal where rustc's grammar makes it a pattern: `-1 =>` is one
// literal pattern, and this build's literal patterns carry no sign.
fn classify(n: i32) -> &'static str {
    match n {
        -1 => "neg-one",
        _ => "other",
    }
}

fn main() {
    println!("{}", classify(-1));
}
