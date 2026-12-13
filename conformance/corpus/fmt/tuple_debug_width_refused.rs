// kind = "refuse"
// code = "BUSTY002"
// phrase = "a width or precision on a tuple's `{:?}`"
// stdout = "(     1,      2)\n"
// exit = 0
//
// A width on a tuple's `{:?}`: rustc carries the spec *through* the value's own
// `Debug`, so each element is padded rather than the tuple as a whole
// (`(     1,      2)`), which is a rendering this build's tuple leaf cannot make.
// The refusal is by name and it names the tuple, rather than printing the tuple
// unpadded — a value smaller than rustc's by four spaces per element, which is the
// wrong output this row exists to keep out.
// ---
fn main() {
    println!("{:>6?}", (1, 2));
}
