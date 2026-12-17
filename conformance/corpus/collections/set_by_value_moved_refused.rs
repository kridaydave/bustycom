// kind = "error"
// code = "E0382"
//
// A set walked by value is moved into the loop, exactly as rustc moves it: the
// walk owns the table it empties, so reading the binding afterwards is `use of
// moved value`. Walking `&set` is the shape that leaves the binding alive.
// ---
use std::collections::BTreeSet;

fn main() {
    let mut s: BTreeSet<i32> = BTreeSet::new();
    s.insert(1);
    for v in s {
        println!("{}", v);
    }
    println!("{}", s.len());
}
