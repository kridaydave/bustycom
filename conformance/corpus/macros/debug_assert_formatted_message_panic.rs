// kind = "pass"
// stdout = "before\n"
// exit = 101
//
// The failing half of `debug_assert_formatted_message.rs`: a false condition whose
// message carries placeholders ends the program at the assert, with rustc's panic
// status 101 and the formatted text on stderr. Both rigs compare stdout and the exit
// status; the text itself is rustc's `haystack has length 7, but must be at least 32`
// and the location prefix this build omits is named in `compiler/corpus/README.md`.
// ---
fn main() {
    println!("before");
    let len = 7usize;
    debug_assert!(len >= 32, "haystack has length {}, but must be at least {}", len, 32usize);
    println!("not reached");
}
