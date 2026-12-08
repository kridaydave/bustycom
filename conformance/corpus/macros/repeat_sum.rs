// kind = "pass"
// stdout = "15\n0\n9\n"
// exit = 0
//
// an arm per shape — empty, one element, and a repetition that recurses —
// with the sum built at expansion time
// ---
// A recursive macro with a repetition and a base arm: `sum!(1, 2, 3)` is
// `1 + sum!(2, 3)`, and the same definition answers an empty invocation.
macro_rules! sum {
    () => { 0 };
    ($head:expr) => { $head };
    ($head:expr, $($tail:expr),+) => { $head + sum!($($tail),+) };
}
fn main() {
    println!("{}", sum!(1, 2, 3, 4, 5));
    println!("{}", sum!());
    println!("{}", sum!(9));
}
