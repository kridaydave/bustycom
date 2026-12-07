struct P { n: i64 }
fn make() -> P { P { n: 1 } }
fn main() {
    make().n = 2;
    println!("{}", 1);
}
