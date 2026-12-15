// kind = "error"
// code = "E0081"
//
// Two variants written with one discriminant value: the tag could not tell them
// apart, so a `match` over it would be ambiguous. rustc's E0081, and this build
// must refuse the declaration rather than write two variants that share a tag.
// ---
enum D {
    A = 1,
    B = 1,
}

fn main() {
    let d = D::B;
    println!("{}", d as u8);
}
