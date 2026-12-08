// `?` on a value that is not a `Result` at all: rustc's E0277.
fn main() {
    let value = 1i32;
    let unwrapped = value?;
    println!("{}", unwrapped);
}
