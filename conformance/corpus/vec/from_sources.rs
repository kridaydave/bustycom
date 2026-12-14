// kind = "pass"
// stdout = "[1, 2, 3]\n2 cd\n[4, 5, 6]\n[7, 8]\n[9, 10, 11] 3\n"
// exit = 0
//
// `Vec::from(source)`: rustc's `From` family for `Vec<T>`. An array literal moves
// (or copies) its elements into a fresh vector; a borrowed slice copies a plain
// element into a fresh block; a `Vec<T>` is the same vector moved through, the
// reflexive `impl<T> From<T> for T`; and an array variable copies its elements.
// ---
fn main() {
    let nums = Vec::from([1i64, 2, 3]);
    println!("{:?}", nums);
    let words = Vec::from(["ab".to_string(), "cd".to_string()]);
    println!("{:?} {}", words.len(), words[1]);
    let slice: &[i64] = &[4, 5, 6];
    let copied = Vec::from(slice);
    println!("{:?}", copied);
    let owned = vec![7i64, 8];
    let moved = Vec::from(owned);
    println!("{:?}", moved);
    let arr = [9u8, 10, 11];
    let bytes = Vec::from(arr);
    println!("{:?} {}", bytes, bytes.len());
}
