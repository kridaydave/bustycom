// kind = "pass"
// stdout = "Some(Less) None\n"
// exit = 0
//
// `PartialOrd::partial_cmp(&1i32, &2i32)`: the borrowed spelling of the same walk,
// answered from the operator's comparison, and `None` for a float pair no order can
// name — which is what distinguishes this trait's answer from `Ord::cmp`.
// ---
fn main() {
    println!("{:?} {:?}", PartialOrd::partial_cmp(&1i32, &2i32), PartialOrd::partial_cmp(&f64::NAN, &1.0f64));
}
