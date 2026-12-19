// kind = "pass"
// stdout = "Some(Less)\nSome(Greater)\nSome(Equal)\nSome(Equal) Some(Greater)\nSome(Equal)\n"
// exit = 0
//
// `PartialOrd::partial_cmp` on a float receiver, which was `BUSTY002` here. All
// three answers are printed at one width and at the other, so an arm that swapped
// `Less` for `Greater` cannot pass on a single direction.
// ---
fn main() {
    println!("{:?}", 1.5f64.partial_cmp(&2.5));
    println!("{:?}", 2.5f64.partial_cmp(&1.5));
    println!("{:?}", 1.5f64.partial_cmp(&1.5));
    println!("{:?} {:?}", 1.5f32.partial_cmp(&1.5f32), f64::INFINITY.partial_cmp(&1.0));
    println!("{:?}", 0.1f64.partial_cmp(&0.1f64));
}
