// kind = "pass"
// stdout = "6000000\n"
// exit = 0
// ---
// A repeat inside a loop body, run two million times: the fill's counter lives in
// the entry block, so the frame does not grow a slot per turn. Counting the slot
// where the repeat appears leaked eight bytes a turn and killed the program at
// exit 139.
fn main() {
    let mut total: i64 = 0;
    let mut i: i64 = 0;
    while i < 2000000 {
        let a = [3i64; 4];
        total = total + a[0];
        i = i + 1;
    }
    println!("{}", total);
}
