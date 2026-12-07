enum E { A }
fn main() {
    let e = E::A;
    match e {
        Nope::A => println!("a"),
    }
}
