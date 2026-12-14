// kind = "pass"
// stdout = "Some(10)\nSome(20)\nSome(30)\nNone\n15\n"
// exit = 0
//
// `s.iter()` read as a value, and `next` taking the element out of it: the
// fourth call answers `None`, so the four lines prove the cursor advanced rather
// than the first element being re-read. A vector's `iter()` hands the element
// where it sits, so the loop's `*value` is the read rustc's does.
// ---
fn main() {
    let values: &[i64] = &[10, 20, 30];
    let mut it = values.iter();
    println!("{:?}", it.next());
    println!("{:?}", it.next());
    println!("{:?}", it.next());
    println!("{:?}", it.next());
    let owned = vec![4u8, 5, 6];
    let mut count = 0;
    for value in owned.iter() {
        count += *value;
    }
    println!("{}", count);
}
