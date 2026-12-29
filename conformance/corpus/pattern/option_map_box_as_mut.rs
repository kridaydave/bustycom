// kind = "pass"
// stdout = "5\n"
// exit = 0
//
// Option::map(Box::as_mut) maps a mutable borrow of the box to its pointee
// ---
struct S { last: Option<Box<i32>> }
fn f(s: &mut S) -> Option<&mut i32> {
    s.last.as_mut().map(Box::as_mut)
}
fn main() {
    let mut s = S { last: Some(Box::new(3)) };
    *f(&mut s).unwrap() = 5;
    println!("{}", *s.last.as_ref().unwrap());
}
