// kind = "error"
// code = "E0277"
//
// `Option<T>`'s parameter is `Sized`, so a binding annotated `Option<CStr>` is rustc's
// `E0277` — the value is never read, which is exactly why the answer has to come
// from the type rather than from a layout. Before the fix this build printed
// `None`, and a later one reached an internal invariant instead.
// ---
use core::ffi::CStr;

fn main() {
    let x: Option<CStr> = None;
    println!("{:?}", x);
}
