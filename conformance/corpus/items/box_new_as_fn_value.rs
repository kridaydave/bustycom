// kind = "pass"
// stdout = "3\n"
// exit = 0
//
// `Box::new` as a function value takes its callable signature from the
// position that expects it
// ---
fn f(r: Result<u8, ()>) -> Result<Box<u8>, ()> {
    r.map(Box::new)
}

fn main() {
    let b = f(Ok(3)).unwrap();
    println!("{}", *b);
}
