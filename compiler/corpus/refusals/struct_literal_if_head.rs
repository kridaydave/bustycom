// The same shape in an `if` condition. One head's rule is every head's: the
// brace where the block belongs is not a struct literal's opening.
struct F {
    a: i64,
}

fn main() {
    if F { a: 1 }.a == 1 {
        println!("yes");
    }
}
