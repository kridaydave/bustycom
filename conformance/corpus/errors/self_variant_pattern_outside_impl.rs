// kind = "error"
// code = "E0433"
//
// The same `Self::Variant(..)` pattern one body outside any impl, where there is
// no `Self` to read. The resolution now asks the body for its own type at the head
// of the path, so this is the case that keeps that head honest: a `Self` with no
// impl must not resolve to whatever type the *scrutinee* happens to be (the
// scrutinee here is `Color`, and resolving the qualifier from it would compile a
// program rustc refuses).
//
// rustc's code for `Self` in a **pattern** is `E0433` — "cannot find `Self` in
// this scope" — where a *type* position gets `E0411` ("cannot find type `Self` in
// this scope"). Both are checked: this case for the pattern, and
// `errors/self_type_outside_impl` for the type position.
// ---
enum Color {
    Ansi(u8),
}

fn f(c: Color) -> u8 {
    match c {
        Self::Ansi(x) => x,
    }
}

fn main() {
    println!("{}", f(Color::Ansi(3)));
}
