// kind = "pass"
// stdout = "1.5, 3 digits\n"
// exit = 0
//
// A `mod name;` a macro writes names a real file, and the items in that file are
// that file's: `sub/mod.rs` declares `struct Digits` inside one function and gives
// it an `impl` in the same block, and the block reads the struct through both.
//
// Every item in the file used to arrive at the invocation's span — `parse_items`
// positions an expansion's output at the call site, and the walk that reads a module
// a macro named went through it — so the whole of `sub/mod.rs` was one span. Spans
// are this build's item identity: the hoist pairs a body's items with the body that
// declared them by span, and a file's worth of one span pairs every one of them with
// whichever body came last. `Digits` was `E0422 cannot find struct, variant or union
// type`, reported at this file's `crate_root!();` with its declaration in
// `sub/mod.rs`.
//
// The map is also what a refusal quotes: serde_core's own `#[inline]` on a function
// in a module its `crate_root!` writes was reported at `lib.rs:106:1`.
// ---
macro_rules! crate_root {
    () => {
        mod sub;
    };
}

crate_root!();

fn main() {
    println!("{}", sub::described());
}
