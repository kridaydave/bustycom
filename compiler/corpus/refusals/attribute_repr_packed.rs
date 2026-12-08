// `#[repr(packed)]` decides the layout of a struct: the backend lays fields out
// in declaration order with their natural alignment, so a packed field is a type
// this build cannot write.
#[repr(packed)]
pub struct Packed {
    a: u8,
    b: u32,
}

fn main() {
    let p = Packed { a: 1, b: 2 };
    println!("{}", p.a);
}
