// kind = "pass"
// stdout = "1 2 3 4 11\n"
// exit = 0
//
// TLDR: a `let` whose pattern carries a written type — `let (a, b): (i64, i64) =
// (1, 2);` — is ordinary Rust and every shape here runs, the annotation checked
// against the initialiser's type rather than ignored.
//
// This was `BUSTY002`, "a pattern with a type annotation is not implemented in
// this build", for *every* annotated pattern: the front end read the type off a
// `let` only when the pattern was a single name, so a tuple, a one-element tuple
// or a nested tuple never reached the checker at all. The checker had read a
// `LetPatStmt`'s type since the pattern path landed and `let None: Option<u8> = a;`
// was its `E0005`; the wall was in front of it, not behind it.
//
// The written type is the pattern's type: `(c,)` against `(i64,)` is a
// one-element tuple on both sides, and `(d, (e, f))` matches the nested tuple the
// initialiser builds.
// ---
fn main() {
    let (a, b): (i64, i64) = (1, 2);
    let (c,): (i64,) = (3,);
    let (d, (e, f)): (i64, (i64, i64)) = (4, (5, 6));
    println!("{} {} {} {} {}", a, b, c, d, e + f);
}
