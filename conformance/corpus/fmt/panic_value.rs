// kind = "pass"
// stdout = "before\n"
// exit = 101
//
// `panic!` with formatted arguments: the lines before it reach stdout and the
// process ends with rustc's panic status. Neither rig compares stderr, so the
// message wording is a convention held by review, not a gate.
// ---
fn main() {
    println!("before");
    panic!("bad {}", 3);
}
