// kind = "pass"
// stdout = "41 41\n42 41\n"
// exit = 0
// notes = "`BUST-772`: a dependent read a `Copy` value from a dependency twice and got `E0382` — the second read was a move, because a `Copy` impl crosses a crate boundary in no record at all. A marker trait has no method, so the `trait-method` records that carry `Clone` have nothing to carry for it, and the dependent's move rules saw a foreign type with no `Copy`. The image now carries the fact as a bit on the type's own `struct` record (`BUSTYMETA12`), and this case is the shape that needs it: `Span` is the `proc_macro2` type every proc-macro crate passes around by value more than once. The first row reads the span twice and prints the same number from both copies — a bit that made the second read legal while giving it the wrong bytes would print two different numbers — and the second row moves a *copy* of it and reads the original again, so a build that answered by leaving the value in place without copying anything still prints `41` here and is not what this row means to prove: the row's claim is that the program runs and the two reads agree."
// ---
use shapes::Span;

fn main() {
    let span = Span::call_site();
    let first = span;
    let second = span;
    println!("{} {}", first.line(), second.line());

    let shifted = Span::call_site();
    let moved = shifted;
    println!("{} {}", moved.line() + 1, shifted.line());
}
