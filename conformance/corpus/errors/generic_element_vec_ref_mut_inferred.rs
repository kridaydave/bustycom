// kind = "pass"
// stdout = "1\n"
// exit = 0
// ---
//
// The mutable form of the case beside it: `fn take<T>(v: &mut Vec<T>)` called as
// `take(&mut v)`. The same element settles, the mutability agrees on both sides, and
// the borrow stays the borrow it was written as.
fn take<T>(v: &mut Vec<T>) -> usize {
    v.len()
}

fn main() {
    let mut v = vec![1u8];
    println!("{}", take(&mut v));
}
