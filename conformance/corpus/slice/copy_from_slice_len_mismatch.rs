// kind = "pass"
// stdout = "before 1\n"
// exit = 101
//
// A copy whose lengths differ panics, as rustc's does, and the line printed
// before it proves the copy did not happen: `after` never reads. Exit 101 is the
// panic both compilers end on, and `a[0]` is still the value the array started
// with, so a build that copied the shorter source and left the rest alone would
// print a third line instead of exiting.
// ---
fn main() {
    let mut a: [u8; 3] = [1, 2, 3];
    let b: [u8; 2] = [8, 9];
    println!("before {}", a[0]);
    a.copy_from_slice(&b);
    println!("after {}", a[0]);
}
