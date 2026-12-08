// `next` takes an element out of the iterator, so it borrows it mutably: rustc's
// E0596 for a binding that was never `mut`.
fn main() {
    let v: [i64; 3] = [1, 2, 3];
    let over = v.into_iter();
    println!("{}", over.next().unwrap_or(-1));
}
