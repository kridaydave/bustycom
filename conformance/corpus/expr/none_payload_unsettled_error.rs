// kind = "error"
// code = "E0282"
//
// The other half of `none_payload_settles_later.rs`: a `None` that nothing settles
// is still rustc's E0282, so the deferred payload may never fall back to a guessed
// integer. rustc reports it at the binding, this build at the `None`; the code is
// the same and the deferral must not make the program compile.
// ---
fn main() {
    let q = None;
    println!("{}", q.is_none());
}
