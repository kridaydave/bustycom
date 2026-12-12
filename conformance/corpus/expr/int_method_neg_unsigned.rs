// kind = "pass"
// stdout = "None Some(0)\n(4294967291, true) (0, false)\nNone (251, true)\nNone Some(0)\n5\n"
// exit = 0
//
// Negation on an unsigned receiver: `-x` is unrepresentable for every non-zero
// value, so the overflow condition is simply a non-zero receiver — the checked form
// answers an empty option and the overflowing one the wrapped value beside its flag.
// ---
fn main() {
    println!("{:?} {:?}", 5u32.checked_neg(), 0u32.checked_neg());
    println!("{:?} {:?}", 5u32.overflowing_neg(), 0u32.overflowing_neg());
    println!("{:?} {:?}", 5u8.checked_neg(), 5u8.overflowing_neg());
    println!("{:?} {:?}", 5u128.checked_neg(), 0u128.checked_neg());
    println!("{}", (-5i32).wrapping_neg());
}
