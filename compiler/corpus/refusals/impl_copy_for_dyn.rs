// `impl Copy for dyn Shape`: an object type has no size of its own — the two
// words live in the reference or the box, not in the object — so there is
// nothing to copy. rustc refuses it with E0206 beside E0117.
//
// The trait is local so the refusal is about the size and not about coherence,
// which is a rule this build does not have: `impl Copy for [u8; 4]` is accepted
// here where rustc's E0117 refuses it.
trait Shape {}

impl Copy for dyn Shape {}

fn main() {}
