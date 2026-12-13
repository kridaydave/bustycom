// kind = "pass"
// stdout = "root text root text\n"
// exit = 0
//
// A `static` reading a relative path on each side of an item `include!` that
// splices a subdirectory: both name the file beside this one. The one above the
// splice pinned that nothing a later walk records reaches backwards, and the one
// below that nothing the splice records survives it.
// ---
static BEFORE: &str = include_str!("expr.rs");

include!("sub/mods.rs");

static AFTER: &str = include_str!("expr.rs");

fn main() {
    println!("{} {}", BEFORE.trim(), AFTER.trim());
    let _ = Between;
}
