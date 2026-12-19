// kind = "error"
// code = "E0277"
// rustc_codes = ["E0277", "E0277"]
//
// A dependency's `pub trait Widget: private::Sealed` cannot be implemented here:
// the supertrait names a module the declaring crate keeps private, so no type in
// this crate can ever prove the bound. rustc answers `E0277`.
//
// The `trait` record carried its *public* supertraits only, and the sealed idiom's
// bound — the one the whole idiom is for — was dropped by the writer rather than
// withheld by name. So `impl helper::Widget for S` compiled here, and the "sealed"
// trait was not sealed: a downstream crate implemented a trait whose declaring
// crate had deliberately made that impossible.
//
// The bound's path cannot cross (it names a private module) but the fact that the
// declaration wrote one does, which is what answers the `impl` here.
// ---
struct S;

impl helper::Widget for S {
    fn draw(&self) -> i64 {
        1
    }
}

fn main() {
    println!("{}", helper::Widget::draw(&S));
}
