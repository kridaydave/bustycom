// kind = "pass"
// stdout = "both\nfields\n"
// exit = 0
//
// A bare unit struct by name is the value, in a tuple element and in a named
// field alike. Read as a binding, `(U, U)` was `E0416` and `S { u: U, .. }`
// matched whatever `u` held — the wrong arm on a program rustc builds.
// ---
struct U;

struct S {
    u: U,
    o: Option<u8>,
}

fn main() {
    let (a, b) = (U, U);
    match (a, b) {
        (U, U) => println!("both"),
        _ => println!("no"),
    }
    let s = S { u: U, o: None };
    match s {
        S { u: U, o: None } => println!("fields"),
        S { u: U, .. } => println!("no"),
    }
}
