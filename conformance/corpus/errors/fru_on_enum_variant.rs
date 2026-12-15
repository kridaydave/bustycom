// kind = "error"
// code = "E0436"
//
// A functional update needs a struct to take the rest of the value from: an enum
// variant has no such thing, and rustc's answer is E0436 rather than a literal
// that quietly leaves the missing fields uninitialised.
// ---
enum E {
    A { x: u8, y: u8 },
}

fn main() {
    let e = E::A { x: 1, ..E::A { x: 0, y: 0 } };
    let _ = e;
}
