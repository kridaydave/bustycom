struct P(i64);
fn main() {
    let p = P(1);
    match p {
        P => println!("x"),
    }
}
