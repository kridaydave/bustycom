// kind = "pass"
// stdout = "false true\n"
// exit = 0
//
// `PartialEq::eq(&1u8, &2u8)` names `Self` from the argument rustc's `eq` declares,
// `&Self` — so the subject is `u8` and the impl is `impl PartialEq for u8`. No row
// here names that impl, because `==` lowers the comparison itself, so the qualified
// path refused with ``the trait bound `u8: PartialEq` is not satisfied: `PartialEq::eq`
// has no impl for it`` — a bound that is satisfied, about an impl that exists.
//
// The qualified spelling writes the `&Self` the method declares, so its two
// arguments are the operator's operands and the answer is the operator's own
// lowering rather than a second table beside it.
// ---
fn main() {
    println!("{} {}", PartialEq::eq(&1u8, &2u8), PartialEq::eq(&1u8, &1u8));
}
