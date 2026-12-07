// A constant divided by zero: rustc refuses it at compile time, and this build
// refuses it rather than emitting a division the CPU would trap on.
fn main() {
    let q = 10 / 0;
    println!("{}", q);
}
