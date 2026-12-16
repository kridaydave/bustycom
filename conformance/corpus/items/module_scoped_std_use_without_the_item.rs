// kind = "pass"
// stdout = "/a/b\n"
// exit = 0
//
// The control that names the gap: the same module and the same `use`, with no `extern
// crate` item anywhere. This passes before and after the item gained a binding below the
// crate root, so a failure here would be the `use` breaking and not the item resolving —
// the two halves of the wall are told apart by this case alone.
// ---
mod holder {
    use std::path::PathBuf;

    pub fn f() -> PathBuf {
        PathBuf::from("/a/b")
    }
}

fn main() {
    println!("{}", holder::f().display());
}
