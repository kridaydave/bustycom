// kind = "pass"
// stdout = "2\n0 é\n2 a\n"
// exit = 0
//
// The index in a `CharIndices` item is a **byte** index, and this is the case that
// tells it from a `char` count: `é` is two bytes, so the `a` after it begins at
// byte 2, where a counter that stepped one per scalar would say 1. Both ways of
// consuming the walk are printed — a function bounded by `Iterator` with its `Item`
// pinned to the pair, and a `for` loop, which this build refused outright before
// the type had an impl (`iterates ... and a type with its own impl Iterator`).
//
// Every line is what rustc prints.
// ---
// A multi-byte scalar first: the second index must be 2, the byte after `é`,
// not 1, which is where a `char` count would put it.
fn first_index<I: Iterator<Item = (usize, char)>>(it: I) -> usize {
    let mut at = 999;
    for pair in it {
        at = pair.0;
    }
    at
}

fn main() {
    println!("{}", first_index("éa".char_indices()));
    for pair in "éa".char_indices() {
        println!("{} {}", pair.0, pair.1);
    }
}
