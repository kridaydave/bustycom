// kind = "pass"
// stdout = "join=/usr/local/lib\nos=Some(\"/usr/local\")\neq=true\n"
// exit = 0
// notes = "`Path::new` over a literal, then `join`, `as_os_str` and an equality against another borrow of the same text."
// ---
//
// `join` appends with a separator and answers the owned `PathBuf`, as rustc does.
// `as_os_str` is rustc's `&OsStr`: the same address beside the same length, so the
// answer is the path's own pair retyped and no copy is made.
//
// The comparison is rustc's `PartialEq for Path`, which compares the bytes; both
// sides here are borrows, which is the shape `Path::new` answers with.
use std::path::Path;

fn main() {
    let p = Path::new("/usr/local");
    println!("join={}", p.join("lib").display());
    println!("os={:?}", p.as_os_str().to_str());
    println!("eq={}", p == Path::new("/usr/local"));
}
