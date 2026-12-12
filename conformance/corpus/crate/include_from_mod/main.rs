// kind = "pass"
// stdout = "99\n"
// exit = 0
//
// A relative `include!` is relative to the file that writes it, so
// `src/sub/mod.rs`'s `include!("b.rs")` splices `src/sub/b.rs` even though a
// `src/b.rs` also exists: rustc's rule is the including file's directory, and
// the package-root search this build used instead spliced the other file's
// `which` — the same program text, a different answer, both exit 0.
// ---
mod b;
mod sub;

fn main() {
    println!("{}", sub::which());
}
