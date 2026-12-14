// kind = "error"
// code = "E0784"
//
// A union expression initialises exactly one field: the bytes hold one value. rustc
// answers two initialisers with `E0784`, and a build that accepted them would have
// to pick a winner between values the source said both are live.
// ---
union U {
    a: u32,
    b: u8,
}

fn main() {
    let u = U { a: 1, b: 2 };
    println!("{}", unsafe { u.a });
}
