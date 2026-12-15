// kind = "error"
// code = "E0425"
//
// Two invocations in one body are two blocks, and the `FN` one arm's block declares
// is no name the other arm's block can see. rustc answers `cannot find value `FN` in
// this scope` here, and the second arm's body only looks like it reads the first
// arm's static.
//
// This is the half that keeps the hoisting honest: an item an expansion declares is
// paired with the block it expanded to, not merely with the function that holds
// both, so a fix for the visible-name case cannot become "every name resolves".
// ---
macro_rules! declares {
    () => {{
        static FN: u8 = 3;
    }};
}

macro_rules! reads {
    () => {{
        println!("{}", FN);
    }};
}

fn main() {
    declares!();
    reads!();
}
