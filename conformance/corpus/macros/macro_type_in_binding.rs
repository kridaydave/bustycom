// kind = "pass"
// stdout = "5\n"
// exit = 0
//
// A macro invocation in a local binding's type (`let x: Ty![u] = 5;`), which
// syn writes as `let unsafe_token: Token![unsafe] = input.parse()?;`. Item and
// function signature types expanded macros already; body bindings kept the
// written invocation.
// ---
macro_rules! Ty {
    [u] => { u8 };
}

fn main() {
    let x: Ty![u] = 5;
    println!("{}", x);
}
