// kind = "pass"
// stdout = "4 1\n"
// exit = 0
//
// `use std;` written below the crate root, and `use std as root;` at it: a
// one-segment `use` names a crate, and every module of a crate reaches every
// crate the build was handed. The leaf binds the shipped root itself, which is
// not a child of the module the `use` sits in — the same fallback the first
// segment of `use std::mem;` takes.
// ---
mod host {
    use std;

    pub fn go() -> usize {
        std::mem::size_of::<u32>()
    }
}

use std as root;

fn main() {
    println!("{} {}", host::go(), root::mem::size_of::<u8>());
}
