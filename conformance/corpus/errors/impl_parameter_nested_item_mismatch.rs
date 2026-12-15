// kind = "error"
// code = "E0271"
// notes = "rustc refuses with E0271 (`IntoIter<Vec<u8>>` yields `Vec<u8>`, the binding asks `u8`); this build emits the same code. The item is one no inline element type spells here, so the answer it prints is the projection itself."
//
// The item a build can spell and the item it cannot: `Vec<Vec<u8>>` yields
// `Vec<u8>`, which no inline element type names here, while the binding pins `T` to
// `u8`. A comparison that only ran where the item is spellable would accept this
// program and refused nothing.
// ---
trait Show {
    fn s(&self) -> i64;
}

impl Show for u8 {
    fn s(&self) -> i64 {
        1
    }
}

trait Marked {
    fn m(&self) -> i64 {
        5
    }
}

struct S<I, T> {
    i: I,
    t: T,
}

impl<I, T> Marked for S<I, T>
where
    I: Iterator<Item = T>,
    T: Show,
{
}

trait Holder {
    type Out: Marked;
}

impl Holder for Vec<Vec<u8>> {
    type Out = S<<Vec<Vec<u8>> as IntoIterator>::IntoIter, u8>;
}

fn main() {
    println!("{}", 4 + 3);
}
