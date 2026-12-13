//! `std::path`, `std::ffi` and `std::process::Stdio`: the three items every
//! proc-macro crate's build script reaches before anything else it does.
//!
//! The path table is the edge cases rustc's `Components` answers differently from
//! a naive scan — trailing separators, a `.` component that is not a component, a
//! root that has no parent, a file name that is only dots, an extension that is
//! the text after the last one. `with_extension` is the same table again, once
//! with an extension to add and once with an empty one that takes the dot away.
//! Every line is compared with `rustc`'s own output by `corpus_diff`, which is
//! what makes the table a claim about behaviour rather than about acceptance.
use std::env;
use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

fn text(label: &str, value: Option<&str>) {
    match value {
        Some(v) => println!("{}={}", label, v),
        None => println!("{}=<none>", label),
    }
}

// rustc's three answer `Option<&OsStr>`, borrowed from the path; this build's
// answer `Option<&str>`, a view into the same text. Both hand the caller a value
// that outlives the statement that made it, which is what a build script reading
// `name.to_str()` out of a `PathBuf` field depends on.
fn name_of(path: &Path) -> Option<&str> {
    match path.file_name() {
        Some(v) => v.to_str(),
        None => None,
    }
}

fn ext_of(path: &Path) -> Option<&str> {
    match path.extension() {
        Some(v) => v.to_str(),
        None => None,
    }
}

fn stem_of(path: &Path) -> Option<&str> {
    match path.file_stem() {
        Some(v) => v.to_str(),
        None => None,
    }
}

fn row(source: &str) {
    let path = Path::new(source);
    println!("--- {:?}", source);
    match path.parent() {
        Some(parent) => println!("parent={}", parent.display()),
        None => println!("parent=<none>"),
    }
    text("name", name_of(&path));
    text("ext", ext_of(&path));
    text("stem", stem_of(&path));
    println!("join={}", path.join("tail").display());
    println!("joinabs={}", path.join("/abs").display());
    println!("joinempty={}", path.join("").display());
    println!("wext={}", path.with_extension("rs").display());
    println!("wextempty={}", path.with_extension("").display());
    println!("wext={}", path.with_extension("rs").display());
    println!("wextempty={}", path.with_extension("").display());
}

fn main() {
    let cases = [
        "", "/", "//", "a", "a/", "a//", "/a", "/a/", "/a/b", "/a/b/", "/a//b", "a/b", "a/b/",
        "./a", ".", "..", "a/.", "a/..", "a/b.txt", ".hidden", "a/.hidden", "//a", "/.", "a/b/.",
        "a.", "....", "a..b",
    ];
    let mut index = 0;
    while index < cases.len() {
        row(cases[index]);
        index = index + 1;
    }

    // `OsString` is an owning value, and `env::var_os` is the call a build script
    // reads `OUT_DIR` with: rustc's answer is an `Option<OsString>` and so is this
    // one, so "not set" and "set to nothing" are told apart.
    let owned = OsString::from("probe/home");
    match owned.to_str() {
        Some(shown) => println!("owned={}", shown),
        None => println!("owned=<not-utf8>"),
    }
    println!("empty={}", OsString::new().is_empty());
    println!("nonempty={}", owned.is_empty());
    println!("eq-str={}", owned == "probe/home");
    println!("ne-str={}", owned != "probe/other");
    let same = OsString::from("probe/home");
    println!("eq-owned={}", owned == same);
    let described: &OsStr = &owned;
    match described.to_str() {
        Some(shown) => println!("as-os-str={}", shown),
        None => println!("as-os-str=<not-utf8>"),
    }

    println!("path-set={}", env::var_os("PATH").is_some());
    println!("absent={}", env::var_os("BUSTY_BUILD_SCRIPT_VARIABLE").is_some());
    match env::var_os("PATH") {
        Some(value) => println!("path-read={}", !value.is_empty()),
        None => println!("path-read=<unset>"),
    }

    // A path built from an `OsString` — `Path::new(&OUT_DIR)` — and one built from
    // a literal, which is the two shapes a build script writes.
    match env::var_os("PATH") {
        Some(value) => {
            let from_env = Path::new(&value).join("probe");
            match from_env.file_name() {
                Some(name) => text("env-name", name.to_str()),
                None => text("env-name", None),
            }
            println!("env-exists={}", Path::new(&value).exists());
            println!("env-isdir={}", Path::new(&value).is_dir());
        }
        None => println!("env-name=<unset>"),
    }
    let literal = Path::new("build").join("probe.rs");
    println!("literal={}", literal.display());
    println!("literal-exists={}", literal.exists());
    println!("probe-exists={}", Path::new("build/probe.rs").exists());
    println!("root-isdir={}", Path::new("/").is_dir());
    println!("root-exists={}", Path::new("/").exists());
    let buf = PathBuf::from("src/main.rs");
    match buf.file_name() {
        Some(name) => text("buf-name", name.to_str()),
        None => text("buf-name", None),
    }
    match buf.extension() {
        Some(ext) => text("buf-ext", ext.to_str()),
        None => text("buf-ext", None),
    }
    match buf.parent() {
        Some(parent) => println!("buf-parent={}", parent.display()),
        None => println!("buf-parent=<none>"),
    }
    println!("same-path={}", PathBuf::from("a/b") == PathBuf::from("a/b"));
    println!("differ-path={}", PathBuf::from("a/b") == PathBuf::from("a/c"));
    match buf.file_stem() {
        Some(stem) => text("buf-stem", stem.to_str()),
        None => text("buf-stem", None),
    }

    // A view held across the statements after it, with two allocations in
    // between: an answer that copied the name is dropped at the end of the
    // statement that made it, and what `held` prints is then whatever reused the
    // block the copy was freed from.
    let held_path = Path::new("out/deps/libprobe.rlib");
    let held = match held_path.file_name() {
        Some(name) => name.to_str().unwrap_or("<not-utf8>"),
        None => "<none>",
    };
    let mut noise = String::from("0123456789abcdef0123456789abcdef");
    noise.push_str("0123456789abcdef0123456789abcdef");
    println!("held={}", held);
    println!("noise-len={}", noise.len());

    // `Stdio` on a `Command`: a probe over the compiler is `stderr(Stdio::null())`
    // and `status()`, and the captured form is `output()` over a pipe.
    let quiet = Command::new("sh").arg("-c").arg("exit 3").stderr(Stdio::null()).status().unwrap();
    println!("exit-code={}", quiet.code().unwrap());
    println!("quiet-success={}", quiet.success());
    let captured = Command::new("sh")
        .arg("-c")
        .arg("printf out; printf err >&2")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .output()
        .unwrap();
    println!("captured-out={}", captured.stdout.len());
    println!("captured-err={}", captured.stderr.len());
    let inherited = Command::new("sh").arg("-c").arg("exit 0").stdin(Stdio::inherit()).status().unwrap();
    println!("inherit-success={}", inherited.success());

    // An environment variable the child is given, then one taken away: the second
    // is what a build script clearing `RUSTC_BOOTSTRAP` writes.
    let shown = Command::new("sh")
        .arg("-c")
        .arg("printf %s \"$BUSTY_GIVEN\"")
        .env("BUSTY_GIVEN", "value")
        .output()
        .unwrap();
    println!("given={}", shown.stdout.len());
    let taken = Command::new("sh")
        .arg("-c")
        .arg("printf %s \"${BUSTY_TAKEN-unset}\"")
        .env("BUSTY_TAKEN", "leaked")
        .env_remove("BUSTY_TAKEN")
        .output()
        .unwrap();
    println!("taken={}", taken.stdout.len());
}
