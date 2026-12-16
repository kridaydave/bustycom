// kind = "pass"
// stdout = "1 a\nz\n2\n"
// exit = 0
//
// A `&` pattern inside an `Option` payload. `Some(&(i, c))` over
// `Option<&(usize, char)>` reads the tuple out of the reference so the inner
// pattern can be matched against it, and that read is a copy into a temp: the
// tuple is `{ i64, i32 }`, twelve bytes, while the reference it comes through is
// one word. A temp sized from the reference rather than the pointee is a
// twelve-byte store into eight bytes — the emitter's own width check refuses
// that as `BUSTY001` instead of writing four bytes past the slot, so this case
// is a refusal rather than a wrong answer before the fix.
//
// Both shapes are here: a `&` pattern with nothing to test inside it, and two
// whose literal test is what makes the pointee read into a temp — one where the
// literal matches and one where it does not, so the second arm's binding is
// filled from the same read.
// ---
fn main() {
    let first = (1usize, 'a');
    let borrowed = Some(&first);
    if let Some(&(i, c)) = borrowed {
        println!("{i} {c}");
    }
    let zero = (0usize, 'z');
    let matched = match Some(&zero) {
        Some(&(0, c)) => c,
        Some(&(_, other)) => other,
        None => 'n',
    };
    println!("{matched}");
    let two = (2usize, 'b');
    let later = match Some(&two) {
        Some(&(0, _)) => 0,
        Some(&(n, _)) => n,
        None => 9,
    };
    println!("{later}");
}
