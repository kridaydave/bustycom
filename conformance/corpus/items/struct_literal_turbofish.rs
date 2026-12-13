// kind = "pass"
// stdout = "10 2\n"
// exit = 0
//
// A struct literal whose template writes a turbofish: `Wrap::<i64> { v: 5 }` names
// the instantiation outright instead of leaving it for the fields and the expected
// type to settle between them. Both front ends used to fold the braces into the
// type, so the literal was refused with the type's own name in the message — and a
// wrong count is still rustc's E0107, reported where it is written.
//
// `a.v * 2` is the claim, not the compile: at `Wrap::<i64>` the field is sixty-four
// bits wide, and the arithmetic would still print here at an inferred `i32`.
// ---
struct Wrap<T> {
    v: T,
}

fn main() {
    let a = Wrap::<i64> { v: 5 };
    let b: Wrap<i32> = Wrap { v: 2 };
    println!("{} {}", a.v * 2, b.v);
}
