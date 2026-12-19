// kind = "pass"
// stdout = "ok true\n"
// exit = 0
//
// A `bool` literal as a const argument: `Flag<true>`, in a type position, in an
// `impl` header, and in a bound. The fast body parser read a bare `true` as the
// start of a *type*, so the argument became a path named `true` and the whole type
// was refused ("the type `Flag < true >` is not implemented in this build") — while
// `Pointed<3>` beside it worked, because an integer literal was already a const
// argument. `syn` classifies a literal as `GenericArgument::Const` by its leading
// token, so a bool belongs with the integers, and `false` is the value zero in the
// slot. In a bound the argument is read by its slot, through `arg_of`, the way a
// struct's const argument is. `quote`'s `HasIterator<true>` — 19 sites, and
// `impl<const B: bool> BitOr for HasIterator<B>` — is the shape this exists for.
// ---
pub struct Flag<const B: bool>;

pub struct Pointed<const N: usize>;

pub trait Held<const B: bool> {
    fn held(self) -> bool;
}

impl Held<true> for Flag<true> {
    fn held(self) -> bool {
        true
    }
}

fn flag() -> Flag<true> {
    Flag
}

fn no_flag() -> Flag<false> {
    Flag
}

fn three() -> Pointed<3> {
    Pointed
}

fn ask<F: Held<true>>(f: F) -> bool {
    f.held()
}

fn main() {
    let _ = no_flag();
    let _ = three();
    println!("ok {}", ask(flag()));
}
