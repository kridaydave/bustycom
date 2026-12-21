// kind = "refuse"
// stdout = "2\n5\n"
// exit = 0
// code = "BUSTY002"
// ---
//
// A **refusal, not an internal error**, and the distinction is the whole case.
//
// `#1676` let a body carrying a sequence's projection reach code generation with
// the projection still open — `<Vec<u8> as IntoIterator>::IntoIter` as a
// by-value parameter, called with `it.count()` — and codegen reported it as
// `BUSTY001 … a body reached codegen with the open type`, which says the compiler
// broke rather than that it lacks a capability. The program is one rustc builds and
// runs; this build refuses it by name, and the sentence is the checker's own:
//
//     the associated type `IntoIter`, which this instantiation does not settle
//
// Both shapes are here because they fail in different places and only one of them
// used to reach codegen: the callee that calls `count()` and the callee that never
// touches its argument. The second is the sharper one — a fault there cannot be a
// body's fault, because the body cannot reach the value.
//
// When `iter.rs` accepts a projection as a chain source this case must be re-read:
// it moves from `refuse` to `pass`, and the promotion is the witness that the
// capability arrived rather than the refusal being papered over.

fn counted(it: <Vec<u8> as IntoIterator>::IntoIter) -> usize {
    it.count()
}

fn ignored(_it: <Vec<u8> as IntoIterator>::IntoIter) -> usize {
    5
}

fn main() {
    let first: Vec<u8> = vec![1u8, 2];
    println!("{}", counted(first.into_iter()));
    let second: Vec<u8> = vec![1u8, 2];
    println!("{}", ignored(second.into_iter()));
}
