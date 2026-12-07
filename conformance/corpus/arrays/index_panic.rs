// kind = "pass"
// stdout = "1\n2\n3\n"
// exit = 101
// ---
// An index past the end at run time: the program exits 101, as rustc's does, and
// prints nothing after the line before it. The words go to stderr, which this rig
// does not compare.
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
