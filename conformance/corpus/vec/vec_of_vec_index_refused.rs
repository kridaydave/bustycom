// kind = "refuse"
// code = "BUSTY002"
// stdout = "20\n"
// exit = 0
//
// `grid[0][1]`: the outer index borrows the inner vector where it sits, and the
// second index would have to read *through* that address — an indexed place whose
// base is another indexed place. This build's index base is a place, not an
// address, so the shape is refused by name. `v[0].len()` and `v[0]` used as a
// value are the two reads it does carry, and `vec_of_vec.rs` is their row.
//
// The `stdout` and `exit` lines are what rustc does with this program.
// ---
fn main() {
    let mut grid: Vec<Vec<i64>> = Vec::new();
    grid.push(vec![10, 20, 30]);
    println!("{}", grid[0][1]);
}
