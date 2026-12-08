// A subslice that is not borrowed: `a[1..3]` names an unsized place, and this
// build has no unsized value to hold it.
fn main() {
    let a = [1, 2, 3];
    let s = a[1..3];
    println!("{}", s[0]);
}
