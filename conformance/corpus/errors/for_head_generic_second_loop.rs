// kind = "error"
// code = "E0382"
//
// Two loops over the same `Copy`-less type parameter: the first head is that
// parameter's own `into_iter`, which moves it, so the second is E0382. Resolving
// the head's desugared call is a probe and must not count as a read, and the read
// it does not count is that same single source read — never the second loop's.
// ---
fn show<I: IntoIterator<Item = u32>>(it: I) -> u32 {
    let mut total = 0;
    for x in it {
        total += x;
    }
    for y in it {
        total += y;
    }
    total
}

fn main() {
    println!("{}", show(vec![1u32, 2]));
}
