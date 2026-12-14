// kind = "pass"
// stdout = "22\n10\n0\n"
// exit = 0
//
// `for piece in values.chunks_exact(2)`: the same walk with the remainder
// dropped — two pieces out of five elements, and none at all when the piece is
// longer than the sequence.
// ---
fn main() {
    let values: &[i64] = &[1, 2, 3, 4, 5];
    let mut sizes = 0i64;
    for piece in values.chunks_exact(2) {
        sizes = sizes * 10 + piece.len() as i64;
    }
    println!("{}", sizes);
    let mut sums = 0;
    for piece in values.chunks_exact(2) {
        sums = sums + piece[0] + piece[1];
    }
    println!("{}", sums);
    let mut short = 0;
    for piece in values.chunks_exact(9) {
        short += piece.len();
    }
    println!("{}", short);
}
