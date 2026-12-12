// kind = "pass"
// stdout = "7 8\n"
// exit = 0
//
// The other half of `errors/box_of_unsized_cstr`: the refusal of a `Box` of a type
// with no size reads the type's identity, so a crate that declares its own **sized**
// `CStr` and boxes one is the one word it really is and prints what rustc prints.
// A rule keyed on the worth `CStr` would pass the refusal case and fail this one.
// ---
struct CStr {
    v: u64,
}

fn main() {
    let b = Box::new(CStr { v: 7 });
    println!("{} {}", b.v, core::mem::size_of::<Box<CStr>>());
}
