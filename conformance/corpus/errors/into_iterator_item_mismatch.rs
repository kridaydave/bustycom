// kind = "error"
// code = "E0271"
//
// A `Vec<bool>` where the bound asks the item to be an `i64`: the subject yields a
// `bool`, and rustc's code for resolving a binding is E0271.
// ---
use core::iter::IntoIterator;

fn count<I>(iter: I) -> i64
where
    I: IntoIterator<Item = i64>,
{
    0
}

fn main() {
    let bad: Vec<bool> = Vec::new();
    println!("{}", count(bad));
}
