// kind = "refuse"
// code = "BUSTY002"
// phrase = "a member the dependency's declaration provides a body for"
// stdout = "2\n"
// exit = 0
//
// A member the declaration provides and no `impl` overrides: its body is the
// declaring crate's, and a metadata image carries a declaration's member list and
// no symbol for a default body, so a dependent cannot call it. Refused as that
// limit rather than as `no function or associated item named` — the name is in the
// trait, and a build that said otherwise would be reporting the wrong thing.
// ---
fn main() {
    println!("{}", helper::Twice::twice("x"));
}
