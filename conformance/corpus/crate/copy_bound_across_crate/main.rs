// kind = "pass"
// stdout = "41 41 41\n"
// exit = 0
// notes = "`BUST-772`'s second question, and a different one from the move rule: a `T: Copy` bound on the dependent's own function, satisfied by a type the dependency declared. The move rule asks `Resolution::is_copy`; a bound asks `Resolution::implements`, and the two answer from different places — `is_copy` from the `copies` table, `implements` from the impl row #1353 carries across the boundary. A build that recorded the fact for one and not the other would compile the two reads in `copy_across_crate` and refuse this program, so the pair is only half-tested by either. Three reads of one value: the first two through the bound, the third an ordinary copy."
// ---
use shapes::Span;

fn keep<T: Copy>(value: T) -> T {
    value
}

fn main() {
    let span = Span::call_site();
    let once = keep(span);
    let twice = keep(span);
    let thrice = span;
    println!("{} {} {}", once.line(), twice.line(), thrice.line());
}
