// kind = "error"
// code = "E0005"
//
// The same head over `Option<&u8>`, which this build carries in its `OptRef` shape
// (a tag beside an address) rather than as an option of a reference: the tag is
// still the unit variant `None`, and the `let` still does not cover `Some`.
// ---
fn main() {
    let b: u8 = 7;
    let a: Option<&u8> = Some(&b);
    let None = a;
    println!("{:?}", a);
}
