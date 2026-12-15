// kind = "pass"
// stdout = "16 8 16 8\n"
// exit = 0
//
// The layout of the types that **contain** `str`: `&str` is the two-word pair, 16
// bytes, and `Box<str>` is the same pair, so neither is a type with no size. The
// refusal this case was written from answered `size_of::<&str>()` with "of a type
// with no size (`core::ffi::CStr`, or a type the driver marks with no size)" — a
// predicate written for the bare unsized `str` (`Ty::StrPointee`) reaching the
// reference to it (`Ty::Str`) instead.
//
// The neighbours are here on purpose: `&u8` and `&[u8]` never refused, which is what
// says the subject was wrong rather than a mark leaking across types.
// ---
fn main() {
    println!(
        "{} {} {} {}",
        std::mem::size_of::<&str>(),
        std::mem::align_of::<&str>(),
        std::mem::size_of::<Box<str>>(),
        std::mem::align_of::<Box<str>>()
    );
}
