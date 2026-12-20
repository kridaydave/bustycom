// `Result<(), std::fmt::Error>::unwrap` on the `Err` side: rustc panics, and this
// build ends the process from the same arm rather than answering as though the
// payload were there. The pair to this program is
// `p90_fmt_result_unwrap.rs`; a call that returned silently on `Err` would print
// the line below instead of stopping at exit status 101.

fn main() {
    println!("before");
    let failed: Result<(), std::fmt::Error> = Err(std::fmt::Error);
    failed.unwrap();
    println!("not reached");
}
