// kind = "refuse"
// stdout = "0\n"
// exit = 0
// code = "BUSTY002"
//
// `zmij`'s own shape, and the one step past what a length may fold today: the length
// is an `if` whose condition is an associated constant. rustc sizes `Table` at 0
// bytes and runs the program; this build folds an associated constant only where the
// whole length is that path (`[u64; Table::COMPRESS]` as a length would be a
// `bool`), so the condition inside a larger expression is refused by name. The case
// is here so the day that fold lands, this file moves to `pass` instead of the gap
// disappearing unnoticed.
// ---
struct Table {
    data: [u64; if Self::COMPRESS { 0 } else { 2 }],
}

impl Table {
    const COMPRESS: bool = true;
}

fn main() {
    println!("{}", std::mem::size_of::<Table>());
}
