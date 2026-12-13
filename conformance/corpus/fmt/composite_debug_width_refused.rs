// kind = "refuse"
// code = "BUSTY002"
// stdout = "Some(     1)\n[     1,      2]\n"
// exit = 0
//
// The same spec through two more composite renderings: an `Option`'s debug pads the
// payload (`Some(     1)`) and a `Vec`'s pads each element (`[     1,      2]`).
// Both are refused by one sentence that names the composite, so the row also pins
// that the payload and the vector take the same wall — a build that answered one of
// them and refused the other would print one right line and lose the other.
// ---
fn main() {
    println!("{:>6?}", Some(1));
    println!("{:>6?}", vec![1, 2]);
}
