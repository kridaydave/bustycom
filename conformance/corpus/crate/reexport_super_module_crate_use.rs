// kind = "pass"
// stdout = "7\n"
// exit = 0
//
// `pub(super)` on a module of a top-level module reaches the whole crate, so a
// `pub(crate) use` of it widens nothing and rustc builds this. Comparing the
// keywords instead of what they reach refused it.
// ---
mod a {
    pub(super) mod inner {
        pub fn f() -> i32 {
            7
        }
    }
}

pub(crate) use a::inner;

fn main() {
    println!("{}", inner::f());
}
