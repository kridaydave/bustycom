// kind = "pass"
// stdout = "10\n20\n30\n"
// exit = 0
// ---
// An array literal, its length in the type, and an index read in a loop.
fn main() {
    let a = [10, 20, 30];
    let mut i = 0;
    while i < 3 {
        println!("{}", a[i]);
        i = i + 1;
    }
}
