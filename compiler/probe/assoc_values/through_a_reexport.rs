// The same item reached under a `use`d name: the qualifier is a binding rather than
// the type's own spelling, and the function is the one it names.
use std::ffi::OsString as O;

fn main() {
    let words = vec![O::from("a"), O::from("bc")];
    let mut total = 0;
    for len in words.iter().map(O::as_os_str).map(|s| s.len()) {
        total = total + len;
    }
    println!("{}", total);
}
