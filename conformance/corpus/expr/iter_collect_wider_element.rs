// kind = "pass"
// stdout = "10\n"
// exit = 0
//
// `collect`'s element comes from the position, and rustc carries it back into the chain
// written at the receiver: `Vec<i64>` from an array's `into_iter()`, `Vec<u8>` from a
// `Some(..)`. Without that the chain settles its open literal on the `i32` fallback
// first and a program rustc runs is refused with types it never had.
// ---
fn main() {
    let a: Vec<i64> = [1, 2, 3].into_iter().collect();
    let b: Vec<u8> = Some(4).into_iter().collect();
    let mut total = 0i64;
    for x in a {
        total += x;
    }
    for y in b {
        total += y as i64;
    }
    println!("{}", total);
}
