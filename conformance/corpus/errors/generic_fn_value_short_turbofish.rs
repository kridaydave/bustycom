// kind = "error"
// code = "E0107"
//
// A generic function's instantiation used as a value names every parameter it has:
// there are no argument types at a value position to infer the rest from, so
// `pair::<u8>` for a two-parameter function is rustc's E0107 and this build answers
// the same code. The row is here because the value position is a new way to write a
// turbofish: a short list used to be refused before a diagnostic could be built
// (the whole path was), and a compiler that guessed the missing parameter instead
// would be accepting a program rustc rejects.
// ---
fn pair<A, B>(a: A, b: B) -> i64 {
    let _ = (a, b);
    1
}

fn main() {
    let f = pair::<u8>;
    println!("{}", f(1u8, 2u8));
}
