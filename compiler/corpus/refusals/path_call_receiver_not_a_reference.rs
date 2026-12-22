// Path syntax gets no method syntax's autoref. `as_os_str` takes `&self`, so
// `OsString::as_os_str(&os)` and `os.as_os_str()` both answer, while the path call
// with the value written out is rustc's E0308 at the argument (`expected
// &OsString, found OsString`). This build borrowed the value there, which made a
// refusal a silent accept: the same over-acceptance read `OsStr::len(os)` as the
// method on a reference and `Path::exists(buf)` as `buf.exists()`.
//
// The other direction is a program, not a promise: `src/bin/assoc_value_path_calls.rs`
// holds `let new = String::new;`, `String::as_str` as a value and the `&`-written
// path calls, so a fix that refuses every `Type::method(receiver)` fails its own
// corpus.
fn main() {
    let os = std::ffi::OsString::from("hi");
    let s = std::ffi::OsString::as_os_str(os);
    println!("{}", s.len());
}
