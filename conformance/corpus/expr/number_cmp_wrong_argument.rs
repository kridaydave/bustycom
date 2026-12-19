// kind = "error"
// code = "E0308"
//
// The other half of `ord_cmp_on_a_number.rs`: the method exists, so an argument of
// the wrong type is rustc's `E0308` and not the `E0599` that said the method does
// not exist. This refusal is what bounds the widening — `cmp` is answered for a
// receiver whose order the operator answers, and for no other argument.
// ---
fn main() {
    println!("{:?}", 1u8.cmp(&0u16));
}
