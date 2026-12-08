// `parse::<u32>()`: the width of a `parse` here is what the surrounding
// expression asks for, and a turbofish on a method call is not a shape this
// build has.
fn main() {
    let value = "12".parse::<u32>().unwrap();
    println!("{}", value);
}
