// kind = "pass"
// stdout = "16\n"
// exit = 0
//
// A `Box` of a type this build could not lay out was refused **with a reason**, and
// the reason had to reach the reader from a `size_of` type argument — the position
// where this defect hid. The refusal belonged to the type's own construction, so it
// was named there rather than reported as a size of nothing.
//
// This case exists because the same wall was once silent: while `Box<str>` had two
// spellings, a written annotation resolved through one path and `Box::from("…")`
// through another, and the compile that should have refused a `Box<str>` printed
// nothing at all — an exit code with no diagnostic, which is worse than a wrong
// number. The surface is implemented now, so the case pins the number instead:
// `size_of::<Box<CStr>>()` is rustc's 16.
// ---
fn main() {
    println!("{}", std::mem::size_of::<Box<core::ffi::CStr>>());
}
