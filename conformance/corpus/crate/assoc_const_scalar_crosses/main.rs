// kind = "pass"
// stdout = "9 true\n4\n"
// exit = 0
//
// An associated constant is a value, not a symbol: the dependency folded it, and
// the image carries the folded scalar, so a dependent reads it where it names it —
// in an expression (`Eff::MAX`, `Eff::ON`) and as a length (`[u8; Tag::WIDTH]`).
//
// `Eff::HIDDEN` is not `pub` and is not in the image, which is the same rule a
// module-level constant obeys. Before the record existed the image carried no
// `impl` value at all and a dependent got `E0599 cannot find variant `MAX` in
// struct `Eff`` — a diagnostic naming a variant the program never wrote.
// ---
fn main() {
    println!("{} {}", helper::Eff::MAX, helper::Eff::ON);
    println!("{}", [0u8; helper::Tag::WIDTH].len());
}
