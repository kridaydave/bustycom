// kind = "pass"
// stdout = "16 8 16\n16 16\n16\n"
// exit = 0
//
// `core::ffi::CStr` has no size, and a *reference* to it is therefore wide:
// rustc's `&CStr` is a data pointer beside a length, 16 bytes at alignment 8,
// where `&T` of a sized type is one word. The refusal in
// `errors/cstr_has_no_size` is about the type itself; this case is the other half
// of the same rule, and a build that answered the refusal by refusing every
// mention of the name would pass that case and fail this one.
//
// `Option<&CStr>` is the wide pointer beside a tag, and a struct that holds one
// reference is 16 bytes: both widths come from the same fact rather than from a
// size table for one case.
// ---
struct Holder<'a> {
    c: &'a core::ffi::CStr,
}

fn main() {
    println!(
        "{} {} {}",
        core::mem::size_of::<&core::ffi::CStr>(),
        core::mem::align_of::<&core::ffi::CStr>(),
        core::mem::size_of::<Option<&core::ffi::CStr>>(),
    );
    println!(
        "{} {}",
        core::mem::size_of::<*const core::ffi::CStr>(),
        core::mem::size_of::<*mut core::ffi::CStr>(),
    );
    println!("{}", core::mem::size_of::<Holder>());
}
