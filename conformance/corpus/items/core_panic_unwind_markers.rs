// kind = "pass"
// stdout = "marker 0 true true\n"
// exit = 0
//
// `core::panic::{RefUnwindSafe, UnwindSafe}` and the `std::panic` re-export of
// them are one item each, so a crate that gives its own zero-sized marker the
// auto-traits rustc's `proc_macro` types have — proc-macro2 writes exactly that
// at `src/marker.rs:3`, `impl UnwindSafe for ProcMacroAutoTraits {}` over a
// `PhantomData` — imports, implements and passes the bound through either path.
// The two are markers with no data, which is the `0`. A bound this build cannot
// prove is refused rather than answered (there are no blanket impls), so the
// `true` is a bound satisfied by a declaration and not by every type.
// ---
use core::panic::RefUnwindSafe;
use std::marker::PhantomData;
use std::panic::UnwindSafe;

#[derive(Copy, Clone)]
struct Marker(PhantomData<()>);

impl UnwindSafe for Marker {}
impl RefUnwindSafe for Marker {}

fn assert_safe<T: UnwindSafe + RefUnwindSafe>(_value: &T) -> bool {
    core::mem::size_of::<T>() == 0
}

fn main() {
    let m = Marker(PhantomData);
    println!("marker {} {} {}", core::mem::size_of::<Marker>(), assert_safe(&m), assert_safe(&m));
}
