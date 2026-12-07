// kind = "pass"
// stdout = "7\n"
// exit = 0
//
// An inline module declaring a file module: `mod outer { pub mod leaf; }` reads
// `outer/leaf.rs` beside the root, because a module's file path follows its own
// logical path, inline levels included. Both compilers have to agree on that
// directory or one of them loads a file the other never read.
// ---
mod outer {
    pub mod leaf;
}

fn main() {
    println!("{}", outer::leaf::value());
}
