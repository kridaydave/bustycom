// A mutable walk of a sequence written in place: rustc extends the temporary
// array's life across the loop, and this build releases a temporary where the
// statement that made it ends, so the walk would name freed storage. Refused by
// name rather than compiled. (rustc compiles this, which is why the row carries
// `BUSTY002`.)
fn main() {
    let mut last = 0;
    for x in &mut [1, 2, 3] {
        *x = *x + 1;
        last = *x;
    }
    println!("{}", last);
}
