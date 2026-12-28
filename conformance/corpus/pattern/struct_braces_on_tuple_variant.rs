// kind = "pass"
// stdout = "true\n"
// exit = 0
//
// `Variant { .. }` is the legal empty braced pattern on a tuple variant
// ---
enum E {
    A(u8),
    B { x: u8 },
}

fn main() {
    let e = E::A(1);
    let ok = match e {
        E::A { .. } => true,
        _ => false,
    };
    println!("{}", ok);
}
