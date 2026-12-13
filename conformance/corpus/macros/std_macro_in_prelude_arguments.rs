// kind = "pass"
// stdout = "ab\n42\ndone\n"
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
// ---
fn main() {
    assert_eq!(format!("{}", 1 + 1).len(), 1);
    assert!(matches!(5, 5));
    assert_eq!(matches!(5, 1), false);
    let v = vec![concat!("a", "b")];
    println!("{}", v[0]);
    println!("{}", format!("{}", 42));
    println!("done");
}
