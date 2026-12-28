// kind = "pass"
// stdout = "2\n"
// exit = 0
//
// A member the declaration provides and no `impl` overrides: its body is the
// declaring crate's, and the side body file now carries the declaration's default
// method across the crate boundary, so a dependent calls it through the trait.
// ---
fn main() {
    println!("{}", helper::Twice::twice("x"));
}
