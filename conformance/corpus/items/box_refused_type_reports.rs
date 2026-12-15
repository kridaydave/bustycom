// kind = "refuse"
// code = "BUSTY002"
// stdout = "16\n"
// exit = 0
//
// A `Box` of a type this build cannot lay out is refused **with a reason**, and the
// reason has to reach the reader from a `size_of` type argument — the position where
// this defect hid. The refusal belongs to the type's own construction, so it is
// named there rather than reported as a size of nothing.
//
// This case exists because the same wall was once silent: while `Box<str>` had two
// spellings, a written annotation resolved through one path and `Box::from("…")`
// through another, and the compile that should have refused a `Box<str>` printed
// nothing at all — an exit code with no diagnostic, which is worse than a wrong
// number.
// ---
fn main() {
    println!("{}", std::mem::size_of::<Box<core::ffi::CStr>>());
}
