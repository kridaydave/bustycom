enum E { A, B(i64) }
fn main() {
    let e = E::B(1);
    match e {
        E::B => println!("b"),
        E::A => println!("a"),
    }
}
