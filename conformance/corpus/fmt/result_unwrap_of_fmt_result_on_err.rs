// kind = "pass"
// stdout = "before\n"
// exit = 101
//
// The `Err` direction of `fmt/result_unwrap_of_fmt_result.rs`: rustc panics with
// ``called `Result::unwrap()` on an `Err` value: Error`` and exits 101, so the line
// after the call is never written. The rig compares stdout and the exit status;
// the message is on stderr and the location prefix in front of it is this build's
// known divergence (`compiler/corpus/README.md`). A call that returned silently on
// `Err` would print `not reached` here.
// ---
fn main() {
    println!("before");
    let failed: Result<(), std::fmt::Error> = Err(std::fmt::Error);
    failed.unwrap();
    println!("not reached");
}
