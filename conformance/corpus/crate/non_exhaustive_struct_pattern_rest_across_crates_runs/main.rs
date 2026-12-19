// kind = "pass"
// stdout = "3\n"
// exit = 0
//
// The mirror of the `E0638` case: the same pattern with the `..` rustc requires is a
// program a dependent may write, and it is irrefutable — a field the declaration adds
// later is what `..` discards. The first cut of the `E0638` check refused this too, so
// the pair is what says the check reads the `..` rather than the type.
// ---
fn main() {
    let c = helper::Config::new();
    let helper::Config { width, .. } = c;
    println!("{}", width);
}
