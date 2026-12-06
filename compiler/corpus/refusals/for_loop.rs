// `for` is the iterator protocol, which needs traits this build does not have.
fn main() {
    for i in 0..3 {
        println!("{}", i);
    }
}
