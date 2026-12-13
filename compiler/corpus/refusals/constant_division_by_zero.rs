// A constant divided by zero: rustc refuses it at compile time under
// `unconditional_panic`, which is denied by default, and this build refuses it
// rather than emitting a division the CPU would trap on. The sentence is rustc's
// own; the operand it names is in the diagnostic's label.
fn main() {
    let q = 10 / 0;
    println!("{}", q);
}
