// kind = "pass"
// stdout = "true false\n"
// exit = 0
//
// `ne` is `PartialEq`'s other member and takes the same `&Self`, so it walked the
// same wall: the trait-qualified spelling refused a comparison the operators answer.
// ---
fn main() {
    println!("{} {}", PartialEq::ne(&1u8, &2u8), PartialEq::ne(&1u8, &1u8));
}
