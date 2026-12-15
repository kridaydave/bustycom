// kind = "error"
// code = "E0583"
// rustc_code = "none"
//
// A `#[path]` naming a file that is not there is still a missing module for this
// build: `E0583`, the code for a `mod` with no file, and a message that names the path
// it could not read. rustc refuses the same program with `error: couldn't find file
// \`src/not_there.rs\`` and no code at all, which is why this case declares
// `rustc_code` as none — both compilers reject the program, and only one of them gives
// a build system a code to classify it by.
// ---
#[path = "not_there.rs"]
mod inner;

fn main() {
    println!("{}", inner::value());
}
