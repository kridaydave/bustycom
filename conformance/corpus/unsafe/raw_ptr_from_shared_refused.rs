// kind = "error"
// code = "E0308"
// ---
// A shared borrow where a `*mut T` is wanted is not a coercion, in either
// compiler: it would hand the callee write access to a borrow that promised none.
// `&T` into `*const T` and `&mut T` into `*mut T` are the pair that does coerce,
// and `unsafe/raw_ptr_from_reference.rs` is the direction this build must accept;
// this file is the direction it must keep refusing.
//
// The call is the position, and the value is written as a borrow at the call so
// that nothing but the mutability separates this from the accepted row.
fn write(p: *mut u8) -> u8 {
    unsafe { *p }
}

fn main() {
    let x: u8 = 7;
    println!("{}", write(&x));
}
