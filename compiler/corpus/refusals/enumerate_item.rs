// `enumerate`'s item is a pair, and a pair is a tuple this build has no type for.
// Refused by name. (rustc compiles this: `BUSTY002` is "not built yet".)
fn main() {
    let v: [i64; 3] = [1, 2, 3];
    for pair in v.iter().enumerate() {
        println!("{}", pair);
    }
}
