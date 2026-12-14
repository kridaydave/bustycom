// kind = "pass"
// stdout = "221\n15\n50\n0\n"
// exit = 0
//
// `for piece in values.chunks(2)`: the walk is an index counter and the binding
// is the subslice at that index, so a short last piece is the piece's own length
// and not the stride. `shape` is 221 because the pieces are 2, 2 and 1 long —
// printing a total alone would read the same for a walk that handed out
// two-element pieces by overrunning the sequence.
// ---
fn main() {
    let values: &[i64] = &[1, 2, 3, 4, 5];
    let mut shape = 0i64;
    for piece in values.chunks(2) {
        shape = shape * 10 + piece.len() as i64;
    }
    println!("{}", shape);
    let mut total = 0;
    for piece in values.chunks(3) {
        for value in piece {
            total += *value;
        }
    }
    println!("{}", total);
    let owned = vec![10i64, 20, 30, 40];
    let mut firsts = 0;
    for piece in owned.chunks(3) {
        firsts += piece[0];
    }
    println!("{}", firsts);
    let none: [i64; 0] = [0; 0];
    let mut empty = 0;
    for piece in none.chunks(4) {
        empty += piece.len();
    }
    println!("{}", empty);
}
