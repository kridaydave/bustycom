// kind = "pass"
// stdout = "20 30 20\n"
// exit = 0
//
// A borrow of an array literal: the literal takes a slot whether or not the
// position names a slice, so `(&[10, 20, 30])[1]` reads it inside the statement
// and a `let` binding keeps it for the whole block, which is rustc's temporary
// lifetime extension. The elements own nothing, so the slot that is never dropped
// releases nothing.
// ---
fn main() {
    let bound = &[10, 20, 30];
    let slice: &[i64] = &[10, 20, 30];
    println!("{} {} {}", bound[1], slice[2], (&[10, 20, 30])[1]);
}
