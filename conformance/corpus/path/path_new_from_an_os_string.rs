// kind = "pass"
// stdout = "display=data/input.csv\nto_str=Some(\"data/input.csv\")\nname=Some(\"input.csv\")\nparent=data\njoin=data/input.csv/x\nos=Some(\"data/input.csv\")\n"
// exit = 0
// notes = "`Path::new(&OsString)`: the constructor borrows an owned OS string, and every reader of the answer is rustc's."
// ---
//
// rustc's `Path::new` takes `impl AsRef<OsStr>`, so an `&OsString` is a path's
// bytes as much as a `&str` is. This build's `Path` is the borrowed unsized type
// rustc's is, so the answer is the `OsString`'s own buffer seen as a path: nothing
// is copied, and the six readers below all see the same bytes.
//
// This is the shape `clap_builder` needs — `impl AsRef<Path> for OsStr` hands
// `Path::new` a borrow of an OS string and returns the answer as a `&Path` — so it
// is written here as the smallest program that exercises it. The `OsString` is
// built with `push` because this build's `OsString` owns its text where rustc's
// borrows a platform buffer; the bytes both compilers read are the same.
use std::ffi::OsString;
use std::path::Path;

fn main() {
    let mut owned = OsString::new();
    owned.push("data/input.csv");
    let p = Path::new(&owned);
    println!("display={}", p.display());
    println!("to_str={:?}", p.to_str());
    println!("name={:?}", p.file_name().and_then(|n| n.to_str()));
    match p.parent() {
        Some(parent) => println!("parent={}", parent.display()),
        None => println!("parent=<none>"),
    }
    println!("join={}", p.join("x").display());
    println!("os={:?}", p.as_os_str().to_str());
}
