// kind = "pass"
// stdout = "[1, 2, 3, 4] [1, 2, 3]\n"
// exit = 0
//
// `Vec::clone(&a)`: rustc resolves the spelling against the type, finds
// `<Vec<T> as Clone>::clone`, and the argument's reference is the receiver the
// method declares. The copy owns its own buffer, so growing the original after
// the clone leaves the copy alone — a byte copy of the header would show `4` in
// both.
// ---
fn main() {
    let mut a = vec![1i64, 2, 3];
    let b = Vec::clone(&a);
    a.push(4);
    println!("{:?} {:?}", a, b);
}
