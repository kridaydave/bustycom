// kind = "refuse"
// code = "BUSTY002"
// stdout = "false\n"
// exit = 0
//
// The same gate one level down: an array position that owns a buffer. A `Vec<u8>`
// position recursed to `u8` and passed, and the position's copied slot then freed a
// buffer the array still named — this program printed its answer and then aborted
// in the allocator (a double free, exit 134), through every operator alike.
//
// The pair of this case and `option_payload_vec_owns_a_buffer` is the shape a
// sentence cannot carry: the body of the nested-order work claimed this program was
// "refused by name" while the case beside it held only the `[String; 1]` form, and
// the `Vec` form went out unreviewed twice.
// ---
fn main() {
    let a = [vec![1u8], vec![2u8]];
    let b = [vec![1u8], vec![2u8]];
    println!("{}", a < b);
}
