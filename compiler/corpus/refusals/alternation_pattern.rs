// An or-pattern: rustc matches `10 | 20 | 30` against each alternative, this
// build's pattern set has one pattern per arm.
fn classify(n: i32) -> &'static str {
    match n {
        10 | 20 | 30 => "tens",
        _ => "other",
    }
}

fn main() {
    println!("{}", classify(20));
}
