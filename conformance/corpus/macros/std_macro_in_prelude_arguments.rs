// kind = "pass"
// stdout = "ab 7 2\n42\ndone\n"
// exit = 0
//
// A standard-library macro written inside another builtin macro's arguments.
// `assert_eq!`, `assert!`, `matches!`, `vec!` and `panic!` are built from the
// invocation's own tokens rather than from a parsed argument list (`matches!`
// takes a pattern, which is not an expression), so before the fragment walk the
// `format!` in `assert_eq!(format!(…).len(), 1)` and the `concat!` in
// `vec![concat!(…)]` were never expanded: they reached the checker as
// invocations, and an invocation that survives expansion is read as a bug in
// this compiler (`BUSTY001`, not a refusal). The walk expands what a prelude
// macro built until none of its own calls is an invocation, and the same shape is
// what a doc fence's `assert_eq!(format!(…), …)` reaches first.
//
// Two of the lines are the ones a fix that only recursed over a parsed argument
// list would miss: `matches!`'s scrutinee and `vec!`'s elements are both read from
// the invocation's tokens, not from an expression list (`vec![seven!(), 2]` is a
// list only because the `;` form was ruled out first).
// ---
macro_rules! seven {
    () => { 7 };
}
fn main() {
    assert_eq!(format!("{}", 1 + 1).len(), 1);
    assert!(matches!(5, 5));
    assert!(matches!(seven!(), 7));
    assert_eq!(matches!(5, 1), false);
    let v = vec![concat!("a", "b")];
    let w = vec![seven!(), 2];
    println!("{} {} {}", v[0], w[0], w[1]);
    println!("{}", format!("{}", 42));
    println!("done");
}
