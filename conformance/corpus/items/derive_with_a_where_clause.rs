// kind = "pass"
// stdout = "[1, 2]\n"
// exit = 0
//
// A `#[derive]` over a type whose bounds are written as a `where` clause —
// clap_builder's `ChildGraph<T>`: `struct ChildGraph<T>(Vec<Child<T>>)` with
// `where T: Sized + PartialEq + Clone`.
//
// The clause belongs after the self type, `impl<T: Clone> Clone for W<T> where T:
// Clone`, and nowhere near the body's `-> W<T>`. Writing it into the parameter list
// instead produced an impl the front end could not parse — `BUSTY001 the impl a
// builtin derive wrote does not parse as items` — which is what this case pins: an
// internal error in a derive is the worst class there is, and a clause in the wrong
// slot reaches it.
//
// The `where` clause also has to be *carried*, not dropped: dropping it would widen
// the impl beyond the declaration's promise, and `Vec<T>`'s `Clone` would then be
// asked of a `T` the declaration says nothing about.
// ---
#[derive(Clone, Debug)]
struct W<T>
where
    T: Clone + PartialEq,
{
    items: Vec<T>,
}

fn main() {
    let w = W { items: vec![1i64, 2] };
    let c = w.clone();
    println!("{:?}", c.items);
}
