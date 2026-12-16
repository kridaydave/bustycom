// A `#[cfg]` on a struct pattern's field decides whether the field is part of the
// pattern at all. rustc drops it: `#[cfg(any())]` on `a: 1u8` leaves `P { .. }`, which
// matches anything, so this prints `one`.
//
// The field matched anyway on master before #1165 — neither front end read an attribute
// run on a struct pattern field, so this printed `other`, a silent wrong answer that the
// differential test could not see because both trees agreed. `proc-macro2` writes one
// `Literal` field twice under `#[cfg(wrap_proc_macro)]` and `#[cfg(not(..))]`, so a build
// that keeps both binds it twice (`E0025`) — which is the wall the fix came from.
//
// A probe rather than a row because it is a shape and not a defect now: nothing in
// `conformance/corpus` carries `#[cfg(any())]` on a pattern field, so a re-break here
// would be invisible to the gate and loud here.

struct P {
    a: u8,
    b: u8,
}

fn main() {
    let p = P { a: 9, b: 2 };
    match p {
        P {
            #[cfg(any())]
            a: 1u8,
            ..
        } => println!("one"),
        _ => println!("other"),
    }
}
