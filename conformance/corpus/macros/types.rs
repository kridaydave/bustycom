// kind = "pass"
// stdout = "201\n14\n"
// exit = 0
//
// `$t:ty` as a local's type, transcribed twice at two instantiations
// ---
macro_rules! typed {
    ($t:ty, $value:expr) => {{ let bound: $t = $value; bound }};
}
fn main() {
    let small: u8 = typed!(u8, 200);
    let large: u64 = typed!(u64, 7);
    println!("{}", small + 1);
    println!("{}", large * 2);
}
