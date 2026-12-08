// `&mut arr` needs `arr` to be one this build may write: an immutable binding is
// rustc's E0596, the same refusal a `&mut` to a struct gets.
fn main() {
    let a = [1, 2, 3];
    let s = &mut a;
    s[0] = 9;
    println!("{}", s[0]);
}
