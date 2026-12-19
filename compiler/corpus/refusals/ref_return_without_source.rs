// A returned `&mut` whose only source is a shared `&T`. rustc refuses it at the
// borrow, E0596, and this build refuses it there too: handing out mutable access
// through a shared reference is a promise no body here can keep.
//
// The body used to be `loop {}`, which diverges and so proves nothing — rustc
// accepts that spelling, and this case was asserting a refusal rustc does not make.
// The borrow is taken here, so both compilers answer the same.
fn leak<T>(x: &T) -> &mut T {
    &mut *x
}

fn main() {
    let a = 1i32;
    let r = leak(&a);
    *r = 2;
    println!("{}", a);
}
