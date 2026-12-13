// kind = "pass"
// stdout = "3 3 3 2\n"
// exit = 0
//
// A slice written as an array literal. The borrow takes the temporary slot the
// literal already occupies in this file, and the slot's view is the slice — the
// same two words `&arr` of a place makes — so a call argument, a `let`, and the
// repeat form `&[7; 3]` each answer the length rustc prints.
// ---
fn count(values: &[i64]) -> usize {
    values.len()
}

fn main() {
    let bound: &[i64] = &[3, 9, 4];
    let filled: &[i64] = &[7; 3];
    let reals: &[f64] = &[1.5, 2.5];
    println!("{} {} {} {}", count(&[3, 9, 4]), bound.len(), filled.len(), reals.len());
}
