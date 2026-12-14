// kind = "pass"
// stdout = "saw 1\nsaw 2\nsaw 3\ntotal 6\n"
// exit = 0
//
// A `for` loop whose head is a generic parameter bounded by `IntoIterator`: rustc
// desugars the head into the parameter's own `into_iter`, and the loop below reads
// that parameter exactly once. Resolving the desugared call to build the walk must
// not leave a second read of the parameter behind, or the source read below is
// E0382 on a value moved once — the shape every `Extend` body in a token-stream
// crate writes, so the whole crate refused on it.
// ---
fn show<I: IntoIterator<Item = u32>>(it: I) -> u32 {
    let mut total = 0;
    for x in it {
        println!("saw {}", x);
        total += x;
    }
    total
}

fn main() {
    let v = vec![1u32, 2, 3];
    println!("total {}", show(v));
}
