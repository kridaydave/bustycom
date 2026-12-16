// kind = "error"
// code = "E0308"
//
// The other direction of the same guard: a `Vec<u8>::pop` answers `Option<u8>` —
// the value, `{ i1, u8 }`, two bytes — and it must not answer a reference to a
// slot the pop has already released. rustc refuses the annotation with `E0308`,
// and this build's must name both the declared and the found type.
// ---
fn main() {
    let a = 7u8;
    let mut v: Vec<u8> = Vec::new();
    v.push(a);
    let got: Option<&u8> = v.pop();
    match got {
        Some(r) => println!("{}", *r),
        None => println!("none"),
    }
}
