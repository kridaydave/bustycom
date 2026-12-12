// Registration accepts a reference return only when a reference parameter supplies
// the borrow. `leak` returns a `&mut T` out of a shared `&T`, which rustc refuses
// (E0596) and this build refuses by name at registration: handing out mutable
// access through a shared reference is a promise no body here can keep.
fn leak<T>(x: &T) -> &mut T {
    loop {}
}

fn main() {
    let a = 1i32;
    let r = leak(&a);
    *r = 2;
    println!("{}", a);
}
