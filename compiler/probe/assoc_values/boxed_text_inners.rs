// The two handovers that move a buffer into an unsized box, each carried as a
// value: `OsString::into_boxed_os_str` and `PathBuf::into_boxed_path`.
use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};

fn main() {
    let to_os: fn(OsString) -> Box<OsStr> = OsString::into_boxed_os_str;
    let to_path: fn(PathBuf) -> Box<Path> = PathBuf::into_boxed_path;
    let a = to_os(OsString::from("ab"));
    let b = to_path(PathBuf::from("cde"));
    let sa: &OsStr = &*a;
    let pb: &Path = &*b;
    match sa.to_str() {
        Some(t) => println!("{} {}", t, pb.display().to_string().len()),
        None => println!("none"),
    }
}
