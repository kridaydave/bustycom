// kind = "error"
// code = "E0119"
//
// The other side of `asref_dyn_distinct_arguments`: two impls that wrote the
// *same* `dyn` argument are one impl of one type, which is rustc's E0119. The
// argument names no type this build can spell, so it is compared as the spelling
// it was written with — that keeps the conflict reported instead of accepting a
// crate rustc refuses.
// ---
trait A {}

struct Mark;

impl AsRef<dyn A> for Mark {}
impl AsRef<dyn A> for Mark {}

fn main() {
    let mark = Mark;
    let _ = mark;
}
