// The bound reached through a return type: a signature is a place a length is
// written, and it is the one the checker never sees.
fn make() -> [i64; 70000] {
    [0; 70000]
}

fn main() {
    println!("{}", make()[0]);
}
