// kind = "pass"
// stdout = "2 2\n"
// exit = 0
//
// A provided member answering an unsized subject. `trait Sized_free` writes a body
// for `size`, and `impl Sized_free for str {}` writes none — so the call runs the
// declaration's own body with `Self = str`, which rustc allows because every trait
// declaration carries an implicit `Self: ?Sized`.
//
// This build read that `Self` as `Sized` and refused the call with `E0277 the size
// for values of type str cannot be known … Self is Sized unless it is written
// ?Sized`, on a program rustc runs. Two lines here because the second is the same
// body reached through `&str` rather than `str`: `fn size(&self)` autoref'd from a
// value and from an already-borrowed one.
// ---
trait SizedFree {
    fn size(&self) -> usize {
        2
    }
}

impl SizedFree for str {}

fn main() {
    let text = "a longer one";
    println!("{} {}", "ab".size(), text.size());
}
