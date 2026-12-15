// kind = "error"
// code = "E0596"
// ---
// `as_mut` behind a shared reference is rustc's E0596: the option is not this
// caller's to mutate, and a compiler that answered the borrow here would hand out
// `&mut T` from a `&Option<T>`.
fn take(o: &Option<u8>) -> u8 {
    o.as_mut().map_or(0u8, |r| *r)
}

fn main() {
    let o = Some(3u8);
    println!("{}", take(&o));
}
