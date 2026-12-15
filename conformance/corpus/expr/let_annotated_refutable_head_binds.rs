// kind = "pass"
// stdout = "5 true 7 1 ok\n"
// exit = 0
//
// The annotated heads that must keep binding: a name that is no constructor is a
// binding with or without a written type, and a unit-struct head over the unit
// struct's own value covers the one value that type has. Closing the annotated hole
// must not turn any of these into a refusal.
// ---
struct S { f: u8 }
struct U;

fn main() {
    let x: u8 = 5;
    let mut y: Option<u8> = Some(1);
    let s: S = S { f: 7 };
    let u: U = U;
    let U = u;
    println!("{} {} {} {} ok", x, y.is_some(), s.f, once());
}

fn once() -> u8 { 1 }
