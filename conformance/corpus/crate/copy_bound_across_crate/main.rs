// kind = "pass"
// stdout = "41 41 41\n"
// exit = 0
// notes = "`BUST-772`'s second question, and a different one from the move rule: a `T: Copy` bound on the dependent's own function, satisfied by a type the dependency declared. The move rule asks `Resolution::is_copy`; a bound asks `Resolution::implements`, and the two would answer apart if only one of them read the image's bit — the bound is what `quote` writes as `U: Into<TokenTree>` beside `Copy` in every macro arm. Three reads of one value: the first two through the bound, the third through an ordinary copy, so a build that answered one path and not the other prints a refusal rather than a wrong number."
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
