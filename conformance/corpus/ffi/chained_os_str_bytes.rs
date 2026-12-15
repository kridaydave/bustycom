// kind = "pass"
// stdout = "chained=4\ntwo_step=4\nlen_chain=4\nheld=4 first=97\npath_chain=7\n"
// exit = 0
//
// A byte view taken off a *chained* borrow — `o.as_os_str().as_bytes()` — beside the
// two-step spelling, a length through the same chain, a view held in a binding and
// one taken off a `Path`. The receiver of `as_bytes` is the borrow `as_os_str`
// answers, which is a view of `o`'s own place, so the view has the same something to
// point at as the two-step form does; the rule that refuses a view of a *temporary*
// still refuses `PathBuf::from("x").as_os_str()` and a `CString` that is not a
// place, which is rustc's E0716 shape.
// ---
use std::os::unix::ffi::OsStrExt;
use std::ffi::{OsStr, OsString};
use std::path::Path;

fn main() {
    let o = OsString::from("abcd");
    println!("chained={}", o.as_os_str().as_bytes().len());

    let s: &OsStr = o.as_os_str();
    println!("two_step={}", s.as_bytes().len());

    println!("len_chain={}", o.as_os_str().len());

    let bytes = o.as_os_str().as_bytes();
    println!("held={} first={}", bytes.len(), bytes[0]);

    let p = Path::new("/a/b.rs");
    println!("path_chain={}", p.as_os_str().as_bytes().len());
}
