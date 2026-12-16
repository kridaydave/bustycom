// kind = "error"
// code = "E0206"
// rustc_codes = ["E0117", "E0206"]
//
// `str` is unsized and never a value of its own: rustc refuses `impl Copy for str`
// with E0206 beside the E0117 its foreign subject draws. This build emits E0206,
// which is the code the refusal row beside it pins, and the list above records the
// one it does not emit.
// ---
impl Copy for str {}

fn main() {}
