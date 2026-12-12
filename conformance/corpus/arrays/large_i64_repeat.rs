// kind = "pass"
// stdout = "0 0 5 -1\n5\n"
// exit = 0
// ---
// A 100000-element repeat of eight-byte elements: what the byte case cannot say,
// that the length is counted in elements rather than bytes and that each element
// is a whole `i64` — the last of them written and read back as `-1` while its
// neighbours keep the fill's 5.
fn main() {
    let a = [0i64; 100000];
    let mut b = [5i64; 100000];
    b[99999] = -1;
    println!("{} {} {} {}", a[0], a[99999], b[0], b[99999]);
    println!("{}", b[50000]);
}
