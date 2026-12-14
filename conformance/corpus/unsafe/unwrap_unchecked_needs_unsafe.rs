// kind = "error"
// code = "E0133"
//
// The `Option` spelling with the `unsafe` block taken away. The method is the
// checker's own on the tag-and-payload shape, so this row is what proves the
// promise is asked for rather than assumed: a build that lowered the payload read
// and forgot the licence accepts a program rustc refuses.
// ---
fn main() {
    let o = Some(7u8);
    println!("{}", o.unwrap_unchecked());
}
