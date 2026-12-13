// kind = "pass"
// stdout = "module text\n"
// exit = 0
//
// The same program one module in: `src/inner.rs` splices `sub/mods.rs` and then
// reads `expr.rs` beside itself. A `mod`-loaded file's directory is recorded by
// the walk, so this resolved correctly before the fix; it is here so a fix cannot
// move the leak into modules instead of removing it.
// ---
mod inner;

fn main() {
    println!("{}", inner::TEXT.trim());
    let _ = inner::Kept;
    let _ = inner::InModule;
}
