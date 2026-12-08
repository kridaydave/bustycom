// kind = "pass"
// stdout = "1\n2\n"
// exit = 0
//
// A `move` closure that writes its capture is `FnMut` over its own copy.
// ---
fn main() {
    let mut n = 0;
    let mut bump = move || {
        n = n + 1;
        n
    };
    println!("{}", bump());
    println!("{}", bump());
}
