// kind = "error"
// code = "E0425"
//
// An inline format argument written in a `macro_rules!` transcriber. rustc
// resolves the name in the macro's own syntax context, where the caller's local
// is not visible, and refuses with `E0425`; this build has no contexts, so it
// refuses the same program under the same code rather than resolving the
// caller's `x` — a different program.
// ---
macro_rules! show {
    () => {
        println!("{x}")
    };
}

fn main() {
    let x = 1i64;
    show!();
}
