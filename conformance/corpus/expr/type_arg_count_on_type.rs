// kind = "error"
// code = "E0107"
//
// A list written on the type names that type's parameters: two written for a type
// that declares one is rustc's arity error at the type segment, not a list the
// function's own parameters absorb.
// ---
use core::mem::MaybeUninit;

fn main() {
    let mut cell = MaybeUninit::<u8, u16>::uninit();
    cell.write(7);
}
