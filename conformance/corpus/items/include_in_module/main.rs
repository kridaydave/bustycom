// kind = "pass"
// stdout = "leaf\n"
// exit = 0
//
// The invocation sits inside an inline `mod`, so the spliced items are the
// module's and not the root's, and the path is read from the directory of the
// file that writes it rather than from the module's own directory — one level
// too deep is where a `mod` rule would put this file.
// ---
mod inner {
    include!("parts/leaf.rs");
}

fn main() {
    println!("{}", inner::named());
}
