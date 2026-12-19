// kind = "pass"
// stdout = "before\n"
// exit = 101
//
// `expect` on an `Err` panics, and rustc's panic ends the process with status 101
// after everything printed before it — so the line before the call proves the arm
// was reached in order rather than the program being refused at build time. Only
// the status is compared to rustc's; the panic's own text is not, because this
// build's panics from a prelude body carry the prelude's location rather than the
// caller's.
//
// The fixture exists for the permissive direction: a build whose `expect` returned
// the error's payload, or a default, or read the `Ok` slot of an `Err`, would
// print a second line and exit 0 — a wrong answer no compile count sees.
// ---
fn main() {
    println!("before");
    let bad: Result<u32, std::num::ParseIntError> = "x".parse();
    println!("{}", bad.expect("parsed a number"));
}
