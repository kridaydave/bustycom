// kind = "pass"
// stdout = "7\n"
// exit = 101
// ---
// A subslice whose end is past the end at run time.
fn main() {
    let a = [7, 8, 9];
    println!("{}", a[0]);
    let mut end = 4;
    while end < 5 {
        let s = &a[0..end];
        println!("{}", s[0]);
        end = end + 1;
    }
}
