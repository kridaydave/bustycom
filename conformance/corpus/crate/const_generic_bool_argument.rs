// kind = "pass"
// stdout = "ok\n"
// exit = 0
//
// A `bool` literal as a const argument: `Flag<true>`. The fast body parser read a
// bare `true` as the start of a *type*, so the argument became a path named `true`
// and the whole type was refused ("the type `Flag < true >` is not implemented in
// this build") — while `Pointed<3>` beside it worked, because an integer literal
// was already a const argument. `syn` classifies a literal as
// `GenericArgument::Const` by its leading token, so a bool belongs with the
// integers, and `false` is the value zero in the slot. `quote`'s
// `impl<const B: bool> BitOr for HasIterator<B>` and its 19 `HasIterator<true>`
// sites are the shape this exists for.
// ---
pub struct Flag<const B: bool>;

pub struct Pointed<const N: usize>;

fn flag() -> Flag<true> {
    Flag
}

fn no_flag() -> Flag<false> {
    Flag
}

fn three() -> Pointed<3> {
    Pointed
}

fn main() {
    let _ = flag();
    let _ = no_flag();
    let _ = three();
    println!("ok");
}
