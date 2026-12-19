// kind = "pass"
// stdout = "2\n"
// exit = 0
//
// TLDR: a binding the whole-body inference settled is borrowed at a `&[T]` parameter as
// its `&Vec<T>`, and the slice view is built from that borrow. `propagate(&global_arg_vec)`
// declares `global: &[Id]` and the binding is a `Vec<Id>` that no annotation named.
//
// Clap's `matcher.propagate_globals(&global_arg_vec)` is the shape: the same function that
// settled `global_arg_vec` in the statement before passes `&Vec<Id>` where `&[Id]` is
// declared. The borrow of the binding is a reference to the binding's *variable*, which is
// a spelling no coercion read, so the view was never built and the call was `E0308 expected
// &[Id], found &{generic}` — one line under the wall the deref coercion cleared.
//
// Both elements are pushed through the settling call, so a view that named the wrong
// storage or the wrong length reads differently here.
// ---
struct Id {
    n: u32,
}

fn fill(into: &mut Vec<Id>, n: u32) {
    into.push(Id { n });
}

fn propagate(global: &[Id]) {
    println!("{}", global.len());
}

fn main() {
    let mut global_arg_vec = Default::default();
    fill(&mut global_arg_vec, 1);
    fill(&mut global_arg_vec, 2);
    propagate(&global_arg_vec);
}
