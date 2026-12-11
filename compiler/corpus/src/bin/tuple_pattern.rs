// A tuple binds by pattern: `let (a, b) = pair;` names the elements apart,
// each by its own field.
fn main() {
    let pair = (1u8, 2u8);
    let (a, b) = pair;
    println!("{} {}", a, b);
}
