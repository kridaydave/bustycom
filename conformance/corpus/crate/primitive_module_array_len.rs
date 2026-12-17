// kind = "pass"
// stdout = "255\n"
// exit = 0
//
// A primitive module's constant in a *length* position: the folder reads
// `core::u8::MAX` through the module and then through the cast, which is the path a
// table that sizes itself by a bound writes.
// ---
fn main() {
    let table = [0u8; core::u8::MAX as usize];
    println!("{}", table.len());
}
