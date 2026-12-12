// kind = "pass"
// stdout = "5 -1 5\n-1\n"
// exit = 0
// ---
// A 100000-element repeat of eight-byte elements: what the byte case cannot say,
// that the length is counted in elements rather than bytes and that each element
// is a whole `i64` — the last of them written and read back as `-1` while its
// neighbours keep the fill's 5. One array, not two: two of these frame 6.4 MiB,
// which is past the frame this build lays out, and a case about element width
// should not also be a case about the stack.
fn main() {
    let mut a = [5i64; 100000];
    a[99999] = -1;
    println!("{} {} {}", a[0], a[99999], a[50000]);
    println!("{}", a[99999]);
}
