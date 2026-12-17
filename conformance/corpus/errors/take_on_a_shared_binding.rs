// kind = "error"
// code = "E0596"
//
// `take` borrows its receiver mutably, so an `Option` bound without `mut` is
// rustc's E0596 rather than a missing method. The distinction is the one the
// method's signature makes: this build answers the same code, because the call is
// `core::mem::replace`'s body and that body needs a writable place.
// ---
fn main() {
    let held = Some(String::from("x"));
    let taken = held.take();
    println!("{:?}", taken);
}
