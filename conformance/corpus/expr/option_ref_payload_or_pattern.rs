// kind = "pass"
// stdout = "a\na\ndone\n"
// exit = 0
//
// TLDR: an or-pattern's alternatives bind one local, and behind a reference that
// local holds the payload's address — so it does not matter which alternative
// took, the option still owns the `String`.
//
// `Some(s) | Some(s)` is the shape an or-pattern takes over an option's payload:
// the checker retargets the second alternative's binding onto the first's local,
// so one local is filled on whichever path matched. Each alternative goes through
// the same binding walk, and each was copying the payload's words by value before
// the fix. Reading it twice with the exit code checked is what separates the
// double free from a correct program. rustc warns that the second alternative is
// unreachable, which is true and beside the point: what is under test is that the
// one local both paths fill is a borrow, so the corpus compares stdout and the
// exit code and not the warning.
// ---
fn main() {
    let o: Option<String> = Some(String::from("a"));
    match &o {
        Some(s) | Some(s) => {
            println!("{s}");
            println!("{s}");
        }
        None => println!("none"),
    }
    println!("done");
}
