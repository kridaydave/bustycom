// kind = "pass"
// stdout = "11 33 4\n97 98 99\n"
// exit = 0
//
// `[T; N]::copy_from_slice`: the array's own buffer is the destination and the
// whole array is the source, so both sides are a data word and a length. Master
// answered `E0599` for the array receiver and `BUSTY002` for the name itself.
// ---
struct Row {
    cells: [i64; 4],
}

fn main() {
    let mut row = Row { cells: [0; 4] };
    let src: [i64; 4] = [11, 22, 33, 44];
    row.cells.copy_from_slice(&src);
    println!("{} {} {}", row.cells[0], row.cells[2], row.cells.len());
    let mut bytes: [u8; 3] = [0; 3];
    bytes.copy_from_slice(b"abc");
    println!("{} {} {}", bytes[0], bytes[1], bytes[2]);
}
