// kind = "pass"
// stdout = "err 7\n"
// exit = 0
//
// `use core::result::Result::Err;` is the import anyhow's own macros need: the
// variant of the shipped `Result`, named one at a time, is the constructor a
// body calls — and a `pub use` of it reaches a body in another module, which is
// where anyhow's `__private` puts it.
// ---
mod inner {
    pub use core::result::Result::Err;

    pub fn fail() -> Result<i64, i64> {
        Err(7)
    }
}

fn main() {
    match inner::fail() {
        Ok(n) => println!("ok {}", n),
        Err(e) => println!("err {}", e),
    }
}
