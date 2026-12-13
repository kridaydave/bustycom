// A range pattern in a `match`: rustc lowers `1..=9` to two comparisons, this
// build's pattern set does not have the form.
fn classify(n: i32) -> &'static str {
    match n {
        1..=9 => "small",
        _ => "large",
    }
}

fn main() {
    println!("{}", classify(4));
}
