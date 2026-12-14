// kind = "pass"
// stdout = "3 3 4\n[7, 8, 9] 3\n8\n8\n"
// exit = 0
// ---
// `as_slice` on a `Vec` and on an array: the same two words, read where they
// are. The bytes a `&[u8]` names are the observable — a view that pointed at the
// wrong word would print other bytes — and an array's view is made from its own
// length rather than the vector's.
fn sum(s: &[i64]) -> i64 {
    let mut total = 0;
    for x in s {
        total += *x;
    }
    total
}

fn main() {
    let owned: Vec<i64> = vec![3, 1, 4];
    let view = owned.as_slice();
    println!("{} {} {}", view.len(), view[0], view[2]);
    let array = [7u8, 8, 9];
    let bytes = array.as_slice();
    println!("{:?} {}", bytes, bytes.len());
    println!("{}", sum(owned.as_slice()));
    println!("{}", array.as_slice()[1]);
}
