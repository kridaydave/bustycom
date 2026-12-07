// kind = "pass"
// stdout = "1\n"
// exit = 0
//
// `pub(super)` on an item of a top-level module reaches the whole crate, so a
// `pub(crate) use` of it widens nothing and rustc builds this. A test that ranked
// the keywords instead of comparing what they reach refused it.
// ---
mod a {
    pub(super) fn h() -> i32 {
        1
    }
}

pub(crate) use a::h;

fn main() {
    println!("{}", h());
}
