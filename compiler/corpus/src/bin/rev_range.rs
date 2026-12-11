// A reversed range in a `for` loop: exclusive and inclusive ends, an empty
// range, and bounds held in locals.
pub fn main() {
    for i in (1..4).rev() { print!("{} ", i); }
    println!("");
    for i in (1..=3).rev() { print!("{} ", i); }
    println!("");
    for i in (5..5).rev() { print!("{} ", i); }
    println!("empty-ok");
    let a = 2; let b = 0;
    for i in (b..a).rev() { print!("{} ", i); }
    println!("");
}
