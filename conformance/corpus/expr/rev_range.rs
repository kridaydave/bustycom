// kind = "pass"
// stdout = "3 2 1 \n3 2 1 \nempty-ok\n1 0 \n"
// exit = 0
//
// A reversed range walked by a `for` loop: exclusive and inclusive ends, an
// empty range, and bounds held in locals — the counter starts at the last
// value and steps down to the first.
// ---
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
