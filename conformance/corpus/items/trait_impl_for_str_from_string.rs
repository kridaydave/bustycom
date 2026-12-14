// kind = "pass"
// stdout = "30\n"
// exit = 0
//
// A crate's own `impl M for str`, called on a `String` binding: rustc takes the
// `Deref` step to `str` and dispatches on the text. `String` is a builtin
// type here with no `Deref` row, so the step has to be the compiler's own — and
// without it the method is `E0599` on a program rustc runs.
//
// The body answers `len * 10` so a build that reached `String`'s own `len` (or
// answered the text's three bytes as the string's capacity) could not print 30
// by accident. `d5` of the heck blind-spot set is this shape.
// ---
trait M {
    fn m(&self) -> u32;
}

impl M for str {
    fn m(&self) -> u32 {
        self.len() as u32 * 10
    }
}

fn main() {
    let s = String::from("abc");
    println!("{}", s.m());
}
