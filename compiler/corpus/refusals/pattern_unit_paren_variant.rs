enum E { A() }
fn main() {
    let e = E::A();
    match e {
        E::A => println!("a"),
        _ => println!("o"),
    }
}
