// kind = "error"
// code = "E0283"
//
// An operator over a type parameter nothing determined, against an unascribed
// literal: `nothing()` leaves `T` open, and `x + 1` must not give it the
// literal's fallback width. rustc asks for an annotation (`E0283`, "the type
// must implement `Default`") and this build refuses by name; before, the
// unification handed `T` the literal's `i32` and the program compiled and
// printed `1` — an answer rustc never gives, on a program it never accepts.
// ---
fn nothing<T: Default>() -> T {
    T::default()
}

fn main() {
    let x = nothing();
    let y = x + 1;
    println!("{}", y);
}
