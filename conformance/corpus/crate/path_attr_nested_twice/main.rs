// kind = "pass"
// stdout = "55\n"
// exit = 0
//
// The same rule one level further in: `a.rs` names `m/b.rs` with a `#[path]`, and the
// `#[path]` inside `m/b.rs` is read relative to the directory `m/b.rs` is in, not to a
// directory named after the file that declared it. Both hops move the file away from
// the by-name search, so a loader that drifted back to the module directory at either
// hop finds no file at all.
// ---
mod a;

fn main() {
    println!("{}", a::mid::leaf::value());
}
