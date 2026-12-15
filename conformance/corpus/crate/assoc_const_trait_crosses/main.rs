// kind = "pass"
// stdout = "11 11\n"
// exit = 0
//
// A constant an `impl Trait for T` writes is reached through the type with the
// trait in scope, in both spellings rustc accepts: `<Tag as Sizing>::N` and
// `Tag::N`. The row names the trait and the self type the way a `trait-method`
// record does, so the dependent binds it to the trait it imported.
//
// The trait's *provided* method is not in this case on purpose: a provided body is
// the declaration's rather than this impl's, and a call to one still refuses by
// name — a stated limit, and a different mechanism from the value.
// ---
use helper::{Sizing, Tag};

fn main() {
    println!("{} {}", <Tag as Sizing>::N, Tag::N);
}
