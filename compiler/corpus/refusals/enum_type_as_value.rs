enum E { A }
fn main() {
    let e = E;
    match e {
        E::A => println!("a"),
    }
}
