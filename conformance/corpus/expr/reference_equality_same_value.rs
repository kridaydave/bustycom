// kind = "pass"
// stdout = "true false true\n"
// exit = 0
// ---
// `PartialEq for &T` is `*self == *other`, so two references compare the values
// they name and never the addresses: `&a == &b` on two `u8`s that both hold `1`
// is `true`, and `&a != &b` is its negation. Lowering a reference pair as an
// address test answers `false` and `true` here with no diagnostic at all, which
// is a wrong value rather than a refusal.
fn main() {
    let a: u8 = 1;
    let b: u8 = 1;
    println!("{} {} {}", &a == &b, &a != &b, &a == &a);
}
