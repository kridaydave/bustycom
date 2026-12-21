// kind = "pass"
// stdout = "display=a/b.txt\nto_str=Some(\"a/b.txt\")\n"
// exit = 0
// notes = "`Path::new` over a `&'static str`, printed through `display` and read back through `to_str`."
// ---
//
// rustc's `Path::new<S: AsRef<OsStr> + ?Sized>(s: &S) -> &Path` borrows the text it
// is handed and answers a `&Path`. This build's `Path` is that borrowed unsized
// type too, so the binding is a borrow of the literal's bytes and both answers are
// rustc's.
//
// `display` is the one place the ownership still differs: rustc answers a
// `Display` adapter that borrows the path, and an unsized value cannot be handed
// back, so this build answers a `PathBuf` holding the same bytes. What is printed
// is the same text either way.
use std::path::Path;

fn main() {
    let p = Path::new("a/b.txt");
    println!("display={}", p.display());
    println!("to_str={:?}", p.to_str());
}
