// Typed locals, inference from the expected type, inference from the other side
// of an operator, shadowing, and `mut` reassignment.
fn main() {
    let inferred = 41;
    println!("{}", inferred + 1);
    let typed: i64 = 3;
    println!("{}", typed * 2);
    // `small` is only ever used with `typed`, so it is an `i64` too: rustc infers
    // it from the use, not from the literal's fallback.
    let small = 2;
    println!("{}", small + typed);
    let shadow = 1;
    println!("{}", shadow);
    let shadow = shadow + 1;
    println!("{}", shadow);
    let shadow: u8 = 7;
    println!("{}", shadow);
    let mut counter: usize = 0;
    counter = counter + 5;
    counter = counter * 2;
    println!("{}", counter);
    let flagged: bool = 3 < 4;
    println!("{}", flagged);
}
