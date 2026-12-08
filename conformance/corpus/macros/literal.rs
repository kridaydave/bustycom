// kind = "pass"
// stdout = "42\n"
// exit = 0
//
// `$value:literal` as an operand
// ---
macro_rules! plus_one {
    ($value:literal) => { $value + 1 };
}
fn main() {
    println!("{}", plus_one!(41));
}
