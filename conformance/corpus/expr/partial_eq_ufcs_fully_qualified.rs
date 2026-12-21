// kind = "pass"
// stdout = "false true\n"
// exit = 0
//
// `<u8 as PartialEq<u8>>::eq(&1u8, &2u8)`: the fully-qualified spelling writes the
// type as well as the trait, and reaches the same dispatcher the bare qualifier
// does — so it refused with the same two false clauses while `==` answered.
// ---
fn main() {
    println!("{} {}", <u8 as PartialEq<u8>>::eq(&1u8, &2u8), <u8 as PartialEq<u8>>::eq(&1u8, &1u8));
}
