// kind = "pass"
// stdout = "7 5\n"
// exit = 0
//
// The compound-assignment forms on a settled width: multiply, subtract, divide, take a
// remainder and add, each with a borrowed operand, which rustc answers through
// `Mul<&u8> for u8` and its kin. A settled integer on the left must not push its own
// width onto the borrowed right operand — the borrow names its own pointee — and a
// reference to an unsuffixed literal takes rustc's `i32` fallback rather than being
// refused because nothing had settled the width yet.
// ---
fn main() {
    let y = 7u8;
    let mut t = 1;
    t *= &y;
    t -= &y;
    t /= 7;
    t %= 10;
    t += &y;
    let f = 2.5f64;
    let z = &f * 2.0;
    println!("{} {}", t, z);
}
