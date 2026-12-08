// kind = "pass"
// stdout = "1 2\n"
// exit = 0
//
// Two files loaded by `mod a;` each define a macro of the same name. A definition
// is scoped to its module, and an offset answers only for its own file: a lookup
// keyed by offset alone reads one file's items as the other's and refuses the
// first call ("defined in another file") or picks the wrong arm.
// ---
mod aa;
mod bb;
fn main() {
    println!("{} {}", aa::f(), bb::f());
}
