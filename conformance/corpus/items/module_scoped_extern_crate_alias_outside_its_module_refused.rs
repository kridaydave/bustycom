// kind = "error"
// code = "E0433"
//
// The direction the fix must not take with it. `extern crate std as s;` binds `s` in the
// module that declares it and nowhere else, so a sibling path through `s` is unresolved.
// A build that made the alias a crate-wide path root — the shape of the fall-through this
// corpus case sits beside, where `alloc` becomes a floor root — would compile this
// program, and rustc refuses it with `E0433`.
//
// `module_scoped_extern_crate_renamed.rs` is the same item with the path inside the
// module that declares it.
// ---
mod holder {
    extern crate std as s;
}

fn main() {
    println!("{}", s::path::PathBuf::from("/a/b").display());
}
