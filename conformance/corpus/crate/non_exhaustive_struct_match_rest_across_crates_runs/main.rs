// kind = "pass"
// stdout = "3\n"
// exit = 0
//
// A `match` on a dependency's `#[non_exhaustive]` struct whose **only** arm is a
// struct pattern with `..`. That pattern is irrefutable — it names the fields it reads
// and discards whatever the declaration may grow — so it covers every value and the
// wildcard the enum cases require is not required here. rustc builds this.
//
// The mirror of the `E0004` pair, and the shape a narrowing is likeliest to take away:
// the check that a non-exhaustive scrutinee needs `_` read the *pattern's spelling*
// (`_`, a binding) instead of asking whether the arm matches whatever it is given, so
// this program was refused `E0004` while its own table said the shape builds.
// ---
fn main() {
    let c = helper::Config::new();
    let n = match c {
        helper::Config { width, .. } => width,
    };
    println!("{}", n);
}
