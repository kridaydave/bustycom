// kind = "refuse"
// code = "BUSTY002"
// stdout = "5\n"
// exit = 0
//
// `ManuallyDrop::into_inner` is the one method of the wrapper whose payload leaves
// by a move out of a generic struct, a shape this build does not lower, so the call
// is refused by the method's own name rather than answered with a move it cannot
// make. rustc's signature takes the wrapper by value rather than `self`, so the
// associated spelling is the one a program writes.
// ---
use core::mem::ManuallyDrop;

fn main() {
    let slot = ManuallyDrop::new(5i64);
    let value = ManuallyDrop::into_inner(slot);
    println!("{}", value);
}
