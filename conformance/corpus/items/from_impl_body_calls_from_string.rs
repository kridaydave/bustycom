// kind = "pass"
// stdout = "a\n"
// exit = 0
// ---
//
// Inside `impl From<W> for OsString`, a call to `OsString::from(String)` must
// pick the `From<String>` impl, not the trait's other conversion candidate: the
// enclosing impl's trait is not a preference between impls of the same trait.
struct W;

impl From<W> for std::ffi::OsString {
    fn from(_: W) -> Self {
        let s = String::from("a");
        std::ffi::OsString::from(s)
    }
}

fn main() {
    let o = std::ffi::OsString::from(W);
    println!("{}", o.to_str().unwrap());
}
