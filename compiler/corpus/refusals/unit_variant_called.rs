enum E { A, B }
fn main() {
    let e = E::A();
    match e {
        E::A => println!("a"),
        E::B => println!("b"),
    }
}
