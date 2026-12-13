// `enumerate` itself is answered now — its item is the pair `(usize, T)`, which the
// store interns like any other tuple. What this build still cannot do is *bind* that
// pair: a `for` pattern that destructures it is refused by name, because a pair is
// what a `HashMap` iterates and the loop's destructuring is its own surface.
// Refused by name. (rustc compiles this: `BUSTY002` is "not built yet".)
fn main() {
    let v: [i64; 3] = [1, 2, 3];
    for (i, x) in v.iter().enumerate() {
        println!("{} {}", i, x);
    }
}
