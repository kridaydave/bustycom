// kind = "pass"
// stdout = "6\n"
// exit = 101
// ---
// An index past the end on the *write* side panics the same way the read side
// does, and the store never lands: the line after it does not run. Printing after
// the write is what tells the two apart — an unchecked store keeps going and
// prints, so this case fails on a build that dropped the write's bounds check.
fn main() {
    let mut a = [1, 2, 3];
    let mut i = 0;
    while i < 3 {
        a[i] = a[i] * 2;
        i = i + 1;
    }
    println!("{}", a[2]);
    a[i] = 9;
    println!("{}", a[0]);
}
