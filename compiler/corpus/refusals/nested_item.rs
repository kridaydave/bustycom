// An item inside a function body is a statement this build does not lower.
fn main() {
    fn inner() -> i32 {
        1
    }
    println!("{}", inner());
}
