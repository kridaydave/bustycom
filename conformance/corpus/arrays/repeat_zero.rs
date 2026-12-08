// kind = "pass"
// stdout = "5 0\n"
// exit = 0
// ---
// A zero-length repeat: its length is 0, and the neighbours it sits beside are
// untouched. What this pins is the length and the values, not the fill's guard —
// a store one past a `[T; 0]` lands in padding `llc` chose and changes nothing a
// program can read, so that shape is held by review, not by this case.
fn main() {
    let mut x: i64 = 5;
    let a = [7i64; 0];
    println!("{} {}", x, a.len());
}
