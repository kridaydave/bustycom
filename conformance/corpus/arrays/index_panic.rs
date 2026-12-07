// kind = "pass"
// stdout = "1\n2\n3\n"
// exit = 101
// ---
// An index past the end at run time: rustc prints its panic words to stderr and
// exits 101, and this compiler does both.
fn main() {
    let a = [1, 2, 3];
    let mut i = 0;
    while i < 3 {
        println!("{}", a[i]);
        i = i + 1;
    }
    let mut j = 3;
    while j < 4 {
        println!("{}", a[j]);
        j = j + 1;
    }
}
