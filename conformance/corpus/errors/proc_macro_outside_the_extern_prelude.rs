// kind = "error"
// code = "E0433"
//
// `proc_macro` is a sysroot crate that is **not** in the extern prelude of a crate
// that is not itself a proc-macro build: rustc resolves it only through an
// `extern crate proc_macro;` item, and a bare `proc_macro::TokenStream` is `E0433`
// there. This build ships the crate as a root module under an internal name for the
// same reason `alloc` is one, so the item is the only way in and the bare path is
// the same refusal — a program rustc rejects must not compile here.
// ---
fn main() {
    let _stream = proc_macro::TokenStream::new();
}
