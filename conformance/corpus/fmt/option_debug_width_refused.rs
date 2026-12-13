// kind = "refuse"
// code = "BUSTY002"
// phrase = "a width or precision on a `{:?}` of a composite value"
// stdout = "Some(     1)\n"
// exit = 0
//
// A width on an `Option`'s `{:?}`: rustc carries the spec through the payload's own
// `Debug`, so the value inside the tag is padded (`Some(     1)`) and the tag is
// not. This build's option leaf writes the tag and the payload through leaves that
// take no width, so it refuses by name. The `Vec` beside it is its own case
// (`vec_debug_width_refused`): a compile stops at the first wall it meets, so one
// file holding both would report a wall it never reached.
// ---
fn main() {
    println!("{:>6?}", Some(1));
}
