// kind = "refuse"
// code = "BUSTY002"
// stdout = "after Some([1, 2])\ntrue\n"
// exit = 0
//
// A `Vec` payload is the shape the ownership gate used to answer wrong. The gate
// asks "would a copy of this payload be a second owner", and the walk answered it by
// recursing into the *element* — `Vec<u8>` recursed to `u8` and said no — though a
// copy of a `Vec`'s own three words always names the buffer. Answering this program
// printed `after Some([97, 102])` out of freed memory, through every operator alike;
// rustc prints the bytes the program actually holds.
//
// The vector and the box now answer that a copy is a second owner. The box is a
// belt: an option of one is refused where it is built today.
// ---
fn main() {
    // The annotations are the point: without them this program is refused where
    // `Some(..)` is *built* and never reaches a comparison, so the case would pass
    // with the clause it documents reverted. Annotated, it reaches the comparison —
    // and with the clause reverted it prints `after Some([97, 102])` out of freed
    // memory, which is the failure this case exists to catch.
    let a: Option<Vec<u8>> = Some(vec![1u8, 2u8]);
    let b: Option<Vec<u8>> = Some(vec![1u8, 2u8]);
    let same = a == b;
    println!("after {:?}", a);
    println!("{}", same);
}
