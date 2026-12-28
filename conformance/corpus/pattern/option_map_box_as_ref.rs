// kind = "pass"
// stdout = "Some(3)\n"
// exit = 0
//
// Option::map(Box::as_ref) passes Box's own associated function as the
// mapper and reads the pointee through the borrow
// ---
struct S {
    last: Option<Box<i32>>,
}
fn f(s: &S) -> Option<&i32> {
    s.last.as_ref().map(Box::as_ref)
}
fn main() {
    let s = S { last: Some(Box::new(3)) };
    println!("{:?}", f(&s));
}
