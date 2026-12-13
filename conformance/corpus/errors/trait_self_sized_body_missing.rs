// kind = "error"
// code = "E0277"
// rustc_code = "E0277"
//
// The body-side half of `where Self: Sized`. A method a trait declaration wrote is
// one body, inherited by every impl, and the declaration promised nothing about the
// type it will be an impl for — so rustc checks that body with `Self: ?Sized`, and a
// use of `Self` that needs a size is `E0277` until the method says otherwise.
//
// This build knows `Self` concretely at each instantiation, which is why it compiled
// the program before the fix and answered `8`: the wrong answer is invisible in the
// output, so the failure has to be the verdict itself. rustc refuses the declaration
// before any impl exists.
//
// The clause that lifts the rule is the pass row beside this one
// (`corpus/items/trait_self_sized_body_lifted.rs`), which writes the same body under
// `where Self: Sized` and prints the sizes it computes, and returns `&Self` from a
// body with no clause — the shape a blanket refusal would also break.
// ---
fn sz<T>() -> usize {
    core::mem::size_of::<T>()
}

trait S {
    fn bytes(&self) -> usize {
        sz::<Self>()
    }
}

struct W {
    v: u64,
}

impl S for W {}

fn main() {
    println!("{}", W { v: 1 }.bytes());
}
