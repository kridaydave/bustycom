// kind = "pass"
// stdout = "2 3 3\n1 [98, 99, 100, 101, 102]\n"
// exit = 0
//
// `split_at` on an array reaches `[T]::split_at` through the unsized coercion,
// so both halves are slices. Typing them as the receiver's own type made
// `low.len()` the array's length (5, where rustc prints 2) and `high[0]` read
// the fat pointer's own first bytes; a byte array's shorter layout then failed
// codegen outright. The halves are slices whatever the receiver was.
// ---
struct Row {
    cells: [i64; 5],
}

fn main() {
    let row = Row { cells: [1, 2, 3, 4, 5] };
    let (low, high) = row.cells.split_at(2);
    println!("{} {} {}", low.len(), high.len(), high[0]);
    let letters: [u8; 6] = [97, 98, 99, 100, 101, 102];
    let (first, rest) = letters.split_at(1);
    println!("{} {:?}", first.len(), rest);
}
