// kind = "error"
// code = "E0425"
//
// The `else` clause runs when the pattern did *not* match, so the names that
// pattern binds are not in its scope: `Some(x)` against `None` reaches the clause
// with `x` unbound, and reading it there is rustc's `E0425`. Checking the clause
// after the pattern let this build read an uninitialised local and print a
// number; checking it before the pattern is what gives it the same answer rustc
// does.
// ---
fn main() {
    let o: Option<i64> = None;
    let Some(x) = o else {
        println!("else sees {x}");
        return;
    };
    println!("{x}");
}
