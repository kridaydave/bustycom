// kind = "pass"
// stdout = "two\nhit\n"
// exit = 0
//
// An or-pattern behind a `&`: `&(1 | 3)` is one reference pattern whose body is
// the alternatives, and `Some(&(1 | 5))` is the same one level in. Each
// alternative tests and binds on its own path, which is the lowering an
// or-pattern already had — reaching the binding walk directly panicked on it.
// ---
fn main() {
    let r: &u8 = &2;
    match r { &(1 | 3) => println!("odd"), &2 => println!("two"), _ => println!("other") }
    let o: Option<&u8> = Some(&5);
    match o { Some(&(1 | 5)) => println!("hit"), _ => println!("miss") }
}
