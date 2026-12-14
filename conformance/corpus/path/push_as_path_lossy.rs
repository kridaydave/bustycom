// kind = "pass"
// stdout = "push=/tmp/a.txt\nabsolute=/abs\ntrailing=/tmp/b\nosstr=inner owned=false lossy=inner\nosstring=abcd len=4 empty=true\nas_path=/a/b/file.rs eq=true\npath_lossy=/a/b/file.rs ext=Some(\"rs\")\ninto=from-string empty=false\njoin=/usr/local/lib name=Some(\"local\")\n"
// exit = 0
//
// The `std::path`/`std::ffi` surface a CLI parser reaches for: `PathBuf::push`
// appends the way `join` does but in place (an absolute argument replaces the
// path, a separator goes between when there is none), `Path::as_path` and
// `PathBuf::as_os_str` answer the borrow rustc's `Deref` returns, `OsStr::new`
// copies the text where rustc borrows it, and `to_string_lossy` on any of the
// four text types answers the borrowed `Cow<str>`. Every separator here is a
// literal `/` on both compilers, and every line is what rustc prints for the
// same source on this host.
// ---
use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};

fn main() {
    let mut p = PathBuf::from("/tmp");
    p.push("a.txt");
    println!("push={}", p.display());
    p.push("/abs");
    println!("absolute={}", p.display());
    let mut q = PathBuf::from("/tmp/");
    q.push("b");
    println!("trailing={}", q.display());

    let name = OsStr::new("inner");
    println!("osstr={} owned={} lossy={}", name.to_str().unwrap_or("<none>"), name.to_owned().is_empty(), name.to_string_lossy().into_owned());

    let mut os = OsString::new();
    os.push("ab");
    os.push("cd");
    println!("osstring={} len={} empty={}", os.as_os_str().to_str().unwrap_or("<none>"), os.len(), OsString::new().is_empty());

    let path = Path::new("/a/b/file.rs");
    let owned = PathBuf::from("/a/b/file.rs");
    let as_path: &Path = owned.as_path();
    println!("as_path={} eq={}", as_path.display(), as_path == path);
    println!("path_lossy={} ext={:?}", path.to_string_lossy().into_owned(), path.extension());

    let owned_text = String::from("from-string");
    let converted: OsString = owned_text.into();
    println!("into={} empty={}", converted.to_str().unwrap_or("<none>"), converted.is_empty());

    let literal = Path::new("/usr/local");
    println!("join={} name={:?}", literal.join("lib").display(), literal.file_name());
}
