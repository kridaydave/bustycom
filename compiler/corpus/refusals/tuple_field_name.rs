// rustc's E0609: a tuple's fields are its positions.
fn main() {
    let pair = (1u8, 2u8);
    println!("{}", pair.x);
}
