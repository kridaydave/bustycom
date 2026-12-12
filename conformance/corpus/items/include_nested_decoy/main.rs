// kind = "pass"
// stdout = "99\n"
// exit = 0
// notes = "`include!` in a nested module resolves beside that module: `sub/a.rs` reads `sub/b.rs`'s 99, and `b.rs` beside the crate root is a decoy"
//
// This is a pin, not a proof: it passes on this build and on any build that reads
// the right file, and what makes it able to fail is the decoy. The include sits in
// `sub/a.rs` and names `b.rs`, and there are two of them — `sub/b.rs` beside the
// includer (99) and `b.rs` beside the crate root (1). A resolution order that
// started at the crate root answered 1 before #232 and answers 99 now.
//
// `mod b;` below is what makes the decoy reachable as a module, so the case needs
// no manifest of its own: the rig's rule that every file is declared somewhere holds
// and the decoy is still a file the include must not read.
// ---
mod b;
mod sub;

fn main() {
    println!("{}", sub::answer());
}
