// kind = "pass"
// stdout = "1 2 a c\n3\n8 9\n"
// exit = 0
//
// `v.split_at(k)`: rustc reaches the slice's cut through the deref a `Vec` has
// to a slice, so the vector's own buffer is the base and the halves borrow it.
// Master answered `E0599`, "no method named `split_at` found for `Vec<i64>`",
// on the deref its `get` and `first` already take.
// ---
fn main() {
    let mut names: Vec<&str> = Vec::new();
    names.push("a");
    names.push("b");
    names.push("c");
    let (head, tail) = names.split_at(1);
    println!("{} {} {} {}", head.len(), tail.len(), head[0], tail[1]);
    println!("{}", names.len());
    let numbers = vec![7i64, 8, 9];
    let (left, right) = numbers.split_at(2);
    println!("{} {}", left[1], right[0]);
}
