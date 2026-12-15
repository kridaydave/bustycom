// kind = "pass"
// stdout = "other\n"
// exit = 0
//
// A `cfg_attr` on a match arm writes the `#[cfg]` its predicate produced, and that
// `cfg` decides whether the arm is compiled: `any()` is false, so the first arm is
// not written and the value falls to `_`. Before this case a build that read the
// `cfg_attr` as "already decided" compiled the first arm and printed `one` — a
// program rustc does not accept as written, and one whose answer differs.
// ---
fn main() {
    let x = 1;
    match x {
        #[cfg_attr(all(), cfg(any()))]
        1 => println!("one"),
        _ => println!("other"),
    }
}
