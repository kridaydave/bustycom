// kind = "pass"
// stdout = "deep\ndeep\nb empty\ndone\n"
// exit = 0
//
// TLDR: `Some(Some(s))` binds the innermost payload and the two tags between it and
// the branch are matched, not copied.
//
// A nested pattern inside a `Some` was refused by name. It is the payload written
// one level in: the payload is read into a local and the inner pattern matches
// against that local, so `Some(Some(s))` hands the `String` to `s` and `Some(None)`
// matches the empty inner tag. The inner pattern's own answer decides who releases
// the payload — when it takes the value over, the payload local does not — which is
// what keeps one buffer from two owners, and the `String` is printed twice to make
// that visible on the exit rather than in the bytes.
//
// The second match runs a payload that is present with an empty inner option: its
// `Some(None)` arm is the one rustc takes, and `b empty` is the proof the empty tag
// and the outer tag are not confused.
// ---
fn main() {
    let a: Option<Option<String>> = Some(Some(String::from("deep")));
    match a {
        Some(Some(s)) => {
            println!("{s}");
            println!("{s}");
        }
        Some(None) => println!("empty"),
        None => println!("absent"),
    }
    let b: Option<Option<String>> = Some(None);
    match b {
        Some(Some(_)) => println!("b some"),
        Some(None) => println!("b empty"),
        None => println!("b absent"),
    }
    println!("done");
}
