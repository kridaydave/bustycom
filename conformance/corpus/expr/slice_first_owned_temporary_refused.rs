// kind = "refuse"
// code = "BUSTY002"
// stdout = "Some(1)\n15\n"
// exit = 0
// phrase = "a `first` of a sequence that is not a place"
//
// `first` on a sequence whose *elements* the statement built: `[1u8, 2]` is a value
// whose slot holds the two bytes, so the answer would borrow storage the statement
// frees — rustc's E0716 for `let x = [1, 2].first();`. A view of a sequence is read
// through the statement's slot (`expr/slice_first_temporary_view.rs`); the sequence
// itself is not, and a build system reads a named refusal as a gap while a dangling
// element address arrives as a number. `vec![1u8, 2].first()` refuses one phrase
// earlier, on the `Vec`'s own surface.
// ---
fn main() {
    println!("{:?}", [1u8, 2].first());
    println!("{}", 15);
}
