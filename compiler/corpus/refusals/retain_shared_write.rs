// `retain`'s predicate is rustc's `FnMut(&T) -> bool`, so a write through its
// parameter is `E0596` — the `&mut T` that `retain_mut` hands over
// (`p102_retain_mut_reborrow`) is one borrow stronger than this one. Narrowing
// that closure parameter to the reference a method call reads through must not
// widen this half: the element is behind a `&`, and rustc refuses it with
// "cannot borrow `*s` as mutable, as it is behind a `&` reference".
fn main() {
    let mut v = vec![String::from("a")];
    v.retain(|s| { s.push('!'); true });
    println!("{:?}", v);
}
