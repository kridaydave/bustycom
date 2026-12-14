// kind = "error"
// code = "E0423"
//
// A call whose only declaration is a type alias: an alias has no constructor,
// so the name in call position is rustc's E0423.
// ---
type Byte = u8;

fn main() {
    Byte();
}
