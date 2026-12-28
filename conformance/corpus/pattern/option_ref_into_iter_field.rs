// kind = "pass"
// stdout = "ok\n"
// exit = 0
//
// Option<&T>.into_iter() in a position expecting option::IntoIter<T> builds
// the declared walk struct rather than the materialised one-item vector
// ---
struct S {
    last: Option<Box<i32>>,
}
fn f<'a>(s: &'a S) -> Option<core::option::IntoIter<&'a i32>> {
    Some(s.last.as_ref().map(Box::as_ref).into_iter())
}
fn main() {
    let s = S { last: Some(Box::new(3)) };
    let _it = f(&s);
    println!("ok");
}
