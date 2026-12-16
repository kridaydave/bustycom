// kind = "pass"
// stdout = "Ident(union)\n"
// exit = 0
// ---
// `impl Debug for Arguments` — rustc's, which forwards to `Display` so a value built
// by `format_args!` prints the text it already formatted where a `Debug` field wants
// it. proc-macro2's `Ident` writes `debug.field(&format_args!("{}", self))`, and the
// missing row refused the crate as `the trait bound Arguments: Debug is not
// satisfied`. The text is the one `Display` answers with, which is what rustc prints.
fn main() {
    let args = format_args!("Ident({})", "union");
    println!("{:?}", args);
}
