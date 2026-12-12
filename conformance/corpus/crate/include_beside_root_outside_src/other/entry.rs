// kind = "pass"
// stdout = "99\n"
// exit = 0
// notes = "a relative `include!` resolves beside the file that writes it, so the crate root `other/entry.rs` reads `other/b.rs` and prints 99; `b.rs` beside the package root is a decoy"
//
// The binary's root is outside `src/`, so the package root and the root's own
// directory are two different places and a relative `include!` has to pick the
// right one. It did not once: before #232 the path was resolved against the
// package root, so this crate printed the decoy's 1 while rustc printed 99 — a
// silent wrong answer with no diagnostic. #232 resolves it beside the including
// file, and this case is the pin on that: the expected 99 is what both compilers
// print now.
// ---
include!("b.rs");

fn main() {
    println!("{}", VALUE);
}
