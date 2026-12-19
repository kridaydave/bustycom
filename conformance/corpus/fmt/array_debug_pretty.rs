// kind = "pass"
// stdout = "[\n    1,\n    2,\n    3,\n]\n[]\n[\n    \"x\",\n    \"yy\",\n]\n[\n    7,\n]\n"
// exit = 0
//
// The `#` alternate form of an array's `{:?}`. Before this, `{:#?}` on any
// composite refused with "a width or precision on a `{:?}` of a composite
// value": the `#` flag never reached the sink — `Formatter::alternate()` was a
// hard-coded `false` — so there was no alternate form anywhere. It is now the
// sink's own flag and the sink carries an indentation depth, so a container
// breaks one element per line, four spaces per level, and an empty one stays
// `[]` because rustc's alternate `DebugList` writes no break at all.
// ---
fn main() {
    let ints = [1i64, 2, 3];
    println!("{:#?}", ints);
    let empty: [i64; 0] = [];
    println!("{:#?}", empty);
    let texts = ["x", "yy"];
    println!("{:#?}", texts);
    let one = [7u8];
    println!("{:#?}", one);
}
