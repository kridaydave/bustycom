// kind = "error"
// code = "E0596"
//
// The neighbour of `split_at_mut_writes_both_halves.rs` that must keep refusing:
// `split_at_mut` takes `&mut self`, so a binding that is not `mut` cannot be split —
// rustc's `E0596`, "cannot borrow `arr` as mutable, as it is not declared as mutable".
//
// This is the line the new lowering has to draw itself. A pair of views built from an
// immutable receiver would compile here and write into storage the program promised not
// to change, which is the direction that costs a value rather than a crate.
// ---
fn main() {
    let arr = [1u32, 2, 3];
    let (a, b) = arr.split_at_mut(1);
    println!("{} {}", a[0], b[0]);
}
