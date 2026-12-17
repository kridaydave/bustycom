// kind = "pass"
// stdout = "before\n"
// exit = 101
//
// `unwrap_err` on an `Ok` panics, and rustc's panic ends the process with status
// 101 after everything printed before it — so the line before the call is the
// part that proves the arms were reached in order rather than the program being
// refused at build time. Only the status is compared to rustc's; the panic's own
// text is not, because this build's panics carry no caller location.
//
// The fixture exists for the permissive direction: an implementation that read
// the `Ok` payload out of the wrong slot would print `7` and exit 0, which is a
// wrong answer no compile count sees.
// ---
fn main() {
    let good: Result<i32, &str> = Ok(7);
    println!("before");
    println!("{}", good.unwrap_err());
}
