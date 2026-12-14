// kind = "error"
// code = "E0382"
//
// `o.unwrap_or(..)` takes the option by value, and `o.unwrap()` after it reads a
// binding that gave its payload away. rustc answers `E0382` for the same program.
// Before the consuming arms recorded the move, this compiled and handed one
// `String` buffer to two owners: it printed freed bytes and then aborted in
// `free()` (`double free detected in tcache 2`).
// ---
fn main() {
    let o: Option<String> = Some(String::from("xyz"));
    println!("{}", o.unwrap_or(String::from("d")));
    println!("{}", o.unwrap());
}
