// kind = "pass"
// stdout = "len=11 text=hello world\nosstr=dir osstr_len=3\nempty_len=0\npath=/a/b/file.rs path_len=12\n"
// exit = 0
//
// The length a `Cow<str>` carries out of `to_string_lossy`, over the four text
// receivers — an `OsString`, a `&OsStr`, an empty `OsString`, a `Path` — the number
// that was silently wrong.
//
// `to_string_lossy` hands back the borrowed half of the `Cow<str>` the checker
// builds, whose `&B` field must be the two-word `Ty::Str` pair the text view is.
// Built at `Ty::Str` — the pair used as a type argument, where a `?Sized` slot
// takes the unsized `str` — the field substituted to a thin pointer to the pair,
// and this row printed a length of 4096 plus a run of heap garbage where rustc
// prints 11: the text read correctly for its first bytes, so printing the text
// alone does not see it. The same disagreement is what LLVM rejected outright as
// `insertvalue operand and field disagree in type`, so this row is red on both
// encoders on master and green on both here.
// ---
use std::ffi::{OsStr, OsString};
use std::path::Path;

fn main() {
    let os = OsString::from("hello world");
    let lossy = os.to_string_lossy();
    println!("len={} text={}", lossy.as_ref().len(), lossy);

    let dir = OsString::from("dir");
    let str_view: &OsStr = &dir;
    let from_ref = str_view.to_string_lossy();
    println!("osstr={} osstr_len={}", from_ref, from_ref.as_ref().len());

    let nothing = OsString::new();
    let empty = nothing.to_string_lossy();
    println!("empty_len={}", empty.as_ref().len());

    let path = Path::new("/a/b/file.rs");
    let path_lossy = path.to_string_lossy();
    println!("path={} path_len={}", path_lossy, path_lossy.as_ref().len());
}
