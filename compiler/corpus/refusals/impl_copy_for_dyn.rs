// `impl Copy for dyn Shape`: an object type has no size of its own — the two
// words live in the reference or the box, not in the object — so there is
// nothing to copy. rustc refuses it with E0206 alone here, and that is the whole
// of rustc's answer: the principal trait is local, so the subject is local and
// coherence has nothing to say. `impl Copy for dyn std::fmt::Debug` is the pair
// that draws E0117 first, and `conformance/corpus/errors/impl_copy_for_unsized_dyn.rs`
// records both codes for it.
trait Shape {}

impl Copy for dyn Shape {}

fn main() {}
