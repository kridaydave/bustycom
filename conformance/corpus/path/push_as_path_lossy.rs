// kind = "pass"
// stdout = "push=/tmp/a.txt\nabsolute=/abs\ntrailing=/tmp/b\nosstr=inner owned=false\nosstring=abcd len=4 empty=true\nas_path=/a/b/file.rs eq=true\ninto=from-string empty=false\njoin=/usr/local/lib name=Some(\"local\")\n"
// exit = 0
//
// The `std::path`/`std::ffi` surface a CLI parser reaches for: `PathBuf::push`
// appends the way `join` does but in place (an absolute argument replaces the
// path, a separator goes between when there is none), `PathBuf::as_path` answers
// the borrow rustc's `Deref` returns, `OsStr::new` copies the text where rustc
// borrows it, `OsString::push` appends, and a `String` reaches `OsString` through
// the `Into<OsString>` bound clap's derive writes. Every path here is a literal
// with `/` separators, so both compilers see the same text, and every line is what
// rustc prints for the same source on this host.
//
// `to_string_lossy` is deliberately not in this case: it is refused by the LLVM
// arm on master itself (`BUSTY001 insertvalue operand and field disagree … '{ ptr,
// i64 }' instead of 'ptr'` — the `Cow<str>` the checker builds inserts a fat text
// view into the `&B` field the emitter writes as a thin pointer), for `OsStr` as
// much as for `Path`. That is an inherited defect in the `Cow` representation, not
// this surface, and it is reported rather than worked around here.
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
    println!("osstr={} owned={}", name.to_str().unwrap_or("<none>"), name.to_owned().is_empty());

    let mut os = OsString::new();
    os.push("ab");
    os.push("cd");
    println!("osstring={} len={} empty={}", os.as_os_str().to_str().unwrap_or("<none>"), os.len(), OsString::new().is_empty());

    let owned = PathBuf::from("/a/b/file.rs");
    let as_path: &Path = owned.as_path();
    println!("as_path={} eq={}", as_path.display(), as_path == Path::new("/a/b/file.rs"));

    let owned_text = String::from("from-string");
    let converted: OsString = owned_text.into();
    println!("into={} empty={}", converted.to_str().unwrap_or("<none>"), converted.is_empty());

    let literal = Path::new("/usr/local");
    println!("join={} name={:?}", literal.join("lib").display(), literal.file_name());
}
