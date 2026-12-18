// kind = "pass"
// stdout = "41 41\n42 41\n"
// exit = 0
// notes = "`BUST-772`: a dependent read a `Copy` value from a dependency twice and got `E0382` — the second read was a move, because nothing about a foreign `Copy` impl reached this crate. A marker trait has no method, so the `trait-method` records that carry `Clone` had nothing to hang a `Copy` row from, and the dependent's move rules saw a foreign type with no `Copy`. The repair is #1353 (`6d719ea7`): a dependency's trait impls cross as `trait-impl` rows, and a foreign `impl Copy` — whose fields the dependent cannot walk — has its head recorded in the table `Resolution::is_copy` reads. This case is that shape and nothing else: `Span` is the `proc_macro2` type every proc-macro crate passes around by value more than once. The first row reads the span twice and prints the same number from both copies, so a build that let the second read through while handing it the wrong bytes prints two different numbers; the second row moves a copy and reads the original again."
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
