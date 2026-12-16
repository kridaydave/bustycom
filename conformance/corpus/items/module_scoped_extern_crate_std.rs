// kind = "pass"
// stdout = "/a/b\n/x/y\n"
// exit = 0
//
// An `extern crate std;` written inside a module binds `std` where it is written, and
// rustc accepts one in any module — the crate root's own item was never special because
// of where it sits, only because that is where every sample put it. Two modules here,
// one of them two deep, so the binding is asked for at both depths, and each one reaches
// `PathBuf` through the item it declared.
//
// Both were `E0433 can't find crate for 'std'` here: the binding pass looked for the
// name in the declaring module first and, not finding it, fell through to a table of
// hidden module names that held only `alloc` and `proc_macro` — `std` and `core` were
// spliced beside the crate root under their own names, so the root's item took the
// "already a child" exit and only a non-root item reached the table.
// ---
mod holder {
    extern crate std;
    use std::path::PathBuf;

    pub fn f() -> PathBuf {
        PathBuf::from("/a/b")
    }
}

mod deep {
    pub mod deeper {
        extern crate std;
        use std::path::PathBuf;

        pub fn g() -> PathBuf {
            PathBuf::from("/x/y")
        }
    }
}

fn main() {
    println!("{}", holder::f().display());
    println!("{}", deep::deeper::g().display());
}
