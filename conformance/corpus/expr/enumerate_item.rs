// kind = "pass"
// stdout = "0 1\n1 2\n2 3\n"
// exit = 0
//
// Promoted from `refusals/enumerate_item.rs`: `enumerate` had carried its item as the
// pair `(usize, T)` for a while, and what this build lacked was the loop that binds
// both halves of it — the pair pattern was refused by name because a pair is what a
// `HashMap` iterates and the loop's destructuring was its own surface. The loop now
// walks the sequence once, binds the pair, and opens the body with the two reads, so
// the case that used to be a refusal is the plain program rustc compiles.
// ---
fn main() {
    let v: [i64; 3] = [1, 2, 3];
    for (i, x) in v.iter().enumerate() {
        println!("{} {}", i, x);
    }
}
