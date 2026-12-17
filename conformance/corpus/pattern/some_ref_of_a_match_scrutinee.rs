// kind = "pass"
// stdout = "first 1\nlast 3\nliteral 5\n"
// exit = 0
//
// TLDR: `Some(ref n)` over a scrutinee that is a value rather than a place — a
// call's answer, a literal — binds a borrow of storage rustc keeps alive past the
// arms, so the binding reads and the borrow is not refused.
//
// rustc releases a `match`/`if let`/`while let` scrutinee temporary at the end of
// the statement, *after* the arms have run, which is what makes `match
// v.first() { Some(ref n) => … }` the idiom for reading an element without
// copying it. This build refused that shape until the scrutinee classifier learned
// the difference between a match's temporary and a `let` statement's: `lower_match`
// materialises the value into a local and defers its drop past the arms, while a
// plain `let` releases it where the pattern has finished binding.
//
// The `let` side is a separate gap and still refuses: rustc extends a
// `let … else` initialiser's temporary to the end of the enclosing block, and this
// build has no block-scoped temporary for it yet. That is a divergence this case
// does not pin and does not claim.
//
// Every line here reads through the borrow: a `first()` call, a `last()` call
// behind `if let`, and a bare `Some(5)` literal.
// ---

fn main() {
    let v = vec![1, 2, 3];
    match v.first() {
        Some(ref n) => println!("first {n}"),
        None => println!("none"),
    }
    if let Some(ref n) = v.last() {
        println!("last {n}");
    }
    match Some(5) {
        Some(ref n) => println!("literal {n}"),
        None => println!("none"),
    }
}
