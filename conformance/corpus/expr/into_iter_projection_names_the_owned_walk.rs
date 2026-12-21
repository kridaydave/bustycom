// kind = "pass"
// stdout = "3\n6\n12\n"
// exit = 0
//
// `<T as IntoIterator>::IntoIter` written as a **type**, at a concrete subject
// and at a parameter. rustc answers it from its own prelude impls — `impl<T>
// IntoIterator for Vec<T> { type IntoIter = std::vec::IntoIter<T> }` — and this
// build has no row for either, so the projection had no binding and every use of
// the written type was refused `E0277` about a bound that holds.
//
// The answer has to be the type `v.into_iter()` itself answers, or a program that
// binds one to the other mismatches one statement later: `sequence_into_iter_walk`
// is the same `alloc::vec::IntoIter<T>` instantiation the call constructs.
//
// The three rows are three ways to write it: the projection over a concrete
// `Vec<u8>` driven by a method, the projection over a parameter whose item is
// declared in the bound, and a `for` loop over a binding whose type is the
// projection. The second row is the shape a carried body's `let walk =
// it.into_iter();` has.
//
// `for_each` rather than only loops, because a `for` loop lowers without naming
// the projection: it is the value's own method surface that needs the type.
// ---
fn sum_of<I: IntoIterator<Item = u8>>(items: I) -> u64 {
    let walk: <I as IntoIterator>::IntoIter = items.into_iter();
    let mut total = 0u64;
    walk.for_each(|item| total += item as u64);
    total
}

fn main() {
    let first: <Vec<u8> as IntoIterator>::IntoIter = vec![1u8, 2].into_iter();
    let mut seen = 0u8;
    first.for_each(|item| seen += item);
    println!("{}", seen);

    println!("{}", sum_of(vec![1u8, 2, 3]));

    let second: <Vec<u8> as IntoIterator>::IntoIter = vec![5u8, 7].into_iter();
    let mut total = 0u64;
    for item in second {
        total += item as u64;
    }
    println!("{}", total);
}
