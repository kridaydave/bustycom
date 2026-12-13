// kind = "pass"
// stdout = "--- a/b.txt\nname=b.txt\next=txt\nstem=b\n--- a/b\nname=b\next=<none>\nstem=b\n--- .hidden\nname=.hidden\next=<none>\nstem=.hidden\n--- a/b/\nname=b\next=<none>\nstem=b\n--- a..b\nname=a..b\next=b\nstem=a.\n--- x.tar.gz\nname=x.tar.gz\next=gz\nstem=x.tar\n--- a.\nname=a.\next=\nstem=a\n--- ..\nname=<none>\next=<none>\nstem=<none>\n--- /\nname=<none>\next=<none>\nstem=<none>\n--- .\nname=<none>\next=<none>\nstem=<none>\nheld=report.txt\nnoise-len=64\nbuf-name=main.rs\nbuf-ext=rs\nbuf-stem=main\nkept-ext=gz\n"
// exit = 0
//
// `Path::file_name`, `extension` and `file_stem` answer a borrow of the path, not
// a copy of it: rustc's `Option<&OsStr>` here is `Option<&str>`, a view into the
// path's own text. The shapes pinned are the ones a copy cannot serve — the view
// returned from a function that only has `&Path`, the view held across the
// statements after it with two allocations in between, and the view read out of
// a `match` whose arm is the last statement. The copy this build used to answer
// was dropped at the end of that statement, so the reader got whatever reused its
// block; every line here is rustc's own output.
//
// The edge cases are the ones `Components` decides: a name with and without an
// extension, a leading dot that is not an extension, a trailing separator that is
// not part of the name, a name whose stem splits at the last dot, and the three
// paths with no file name at all (`..`, `/`, `.`).
// ---
use std::path::{Path, PathBuf};

// rustc answers `Option<&OsStr>` here, borrowed from the path it was asked of;
// this build answers `Option<&str>`, a view into the same text. What both must
// do is hand back a value that outlives the statement that made it: a copy
// dropped at the end of that statement reads whatever reused its block.
fn name_of(path: &Path) -> Option<&str> {
    path.file_name().and_then(|s| s.to_str())
}

fn ext_of(path: &Path) -> Option<&str> {
    path.extension().and_then(|s| s.to_str())
}

fn stem_of(path: &Path) -> Option<&str> {
    path.file_stem().and_then(|s| s.to_str())
}

fn show(label: &str, value: Option<&str>) {
    match value {
        Some(v) => println!("{}={}", label, v),
        None => println!("{}=<none>", label),
    }
}

fn main() {
    let cases = ["a/b.txt", "a/b", ".hidden", "a/b/", "a..b", "x.tar.gz", "a.", "..", "/", "."];
    let mut i = 0;
    while i < cases.len() {
        let path = Path::new(cases[i]);
        println!("--- {}", cases[i]);
        show("name", name_of(&path));
        show("ext", ext_of(&path));
        show("stem", stem_of(&path));
        i = i + 1;
    }

    // The view held across the statements that follow it, with two allocations
    // in between: a build that answered a copy would print whatever took the
    // block the copy was dropped from.
    let path = Path::new("dir/report.txt");
    let held = match path.file_name() {
        Some(name) => name.to_str().unwrap_or("<none>"),
        None => "<none>",
    };
    let mut noise = String::from("0123456789abcdef0123456789abcdef");
    noise.push_str("0123456789abcdef0123456789abcdef");
    println!("held={}", held);
    println!("noise-len={}", noise.len());

    // The same view out of a `PathBuf`'s own buffer, taken through the `&Path`
    // a `&PathBuf` reads as.
    let buf = PathBuf::from("src/main.rs");
    show("buf-name", name_of(&buf));
    show("buf-ext", ext_of(&buf));
    show("buf-stem", stem_of(&buf));

    // An extension is a view too: its text is the path's own.
    let dotted = Path::new("archive.tar.gz");
    match dotted.extension() {
        Some(ext) => {
            let kept = ext.to_str().unwrap_or("<none>");
            println!("kept-ext={}", kept);
        }
        None => println!("kept-ext=<none>"),
    }
}
