// kind = "pass"
// stdout = "alpha\n42 42\n[alpha] 43\n7 14\ntrue true\n7 8\n"
// exit = 0
//
// Inline format arguments: `{key}` captures a local by name instead of taking a
// slot in the argument list, mixed with a positional argument in the same string,
// with `{:?}` on an inline name, with a `const`, with a `static`, and with a
// `bool` both ways.
// `eprintln!` takes one too: its bytes go to stderr, which no rig compares, so
// what it pins is that the same expansion accepts the shape on the other sink.
// ---
const WIDTH: i64 = 7;
static SEVEN: i64 = 7;

fn main() {
    let key = "alpha";
    let n = 42i64;
    let flag = true;
    println!("{key}");
    println!("{n} {n:?}");
    println!("[{key}] {}", n + 1);
    println!("{WIDTH} {}", WIDTH * 2);
    println!("{flag} {flag:?}");
    println!("{SEVEN} {}", SEVEN + 1);
    eprintln!("{n}");
}
