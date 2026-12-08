// kind = "pass"
// stdout = "out\nout2\n"
// exit = 0
//
// `eprintln!` writes the same formatted text to stderr: a stdout comparison sees
// only the two lines `println!` wrote, so a build that sent it to stdout fails.
// ---
fn main() {
    println!("out");
    eprintln!("err {}", 1);
    println!("out2");
}
