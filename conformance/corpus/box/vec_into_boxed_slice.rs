// kind = "pass"
// stdout = "3 b\n"
// exit = 0
//
// `Vec::into_boxed_slice` hands the vector's block and live length to a
// `Box<[T]>`; the vector's own words are emptied so the block has one owner.
// ---
fn main() {
    let mut v: Vec<String> = Vec::new();
    v.push(String::from("a"));
    v.push(String::from("b"));
    v.push(String::from("c"));
    let b: Box<[String]> = v.into_boxed_slice();
    println!("{} {}", b.len(), b[1]);
}
