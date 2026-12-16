// kind = "pass"
// stdout = "/a/b\n"
// exit = 0
//
// The renamed spelling of the same item: `extern crate std as s;` binds `s`, not `std`,
// so a build that bound the crate under its own name and ignored the alias would refuse
// the `use s::…` below. rustc accepts both spellings in any module.
//
// This was `E0433 can't find crate for 'std'` beside a second `BUSTY002 an import from
// crate 's' is not implemented in this build` on the `use`: the first refusal came from
// the binding pass, and the import then had no crate to resolve against.
// ---
mod holder {
    extern crate std as s;
    use s::path::PathBuf;

    pub fn f() -> PathBuf {
        PathBuf::from("/a/b")
    }
}

fn main() {
    println!("{}", holder::f().display());
}
