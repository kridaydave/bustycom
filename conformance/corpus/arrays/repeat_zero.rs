// kind = "pass"
// stdout = "5 0\n"
// exit = 0
// ---
// A zero-length repeat fills nothing: the length is tested before the first
// store, so no element is written past the end of a `[T; 0]`.
fn main() {
    let mut x: i64 = 5;
    let a = [7i64; 0];
    println!("{} {}", x, a.len());
}
