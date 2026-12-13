// kind = "pass"
// stdout = "4 16\n"
// exit = 0
//
// A length chosen by a literal `if`: rustc folds it before any type is sized, and so
// must this build — the length is a constant expression like `2 * 3`, not a shape to
// refuse. Both branches are folded only through the taken one, which is why the
// untaken `0` arm of the first array is never the length and the untaken `0` arm of
// the second never claims a zero-sized element.
// ---
fn main() {
    let a: [u8; if true { 4 } else { 0 }] = [1, 2, 3, 4];
    println!("{} {}", a.len(), std::mem::size_of::<[u64; if false { 0 } else { 2 }]>());
}
