// A trait's method that takes a receiver, named by the trait path in value
// position: rustc's E0790. The method has no `Self` to be called on, so there is
// no value the name could be.
trait Maker {
    fn make() -> u8;
}

fn main() {
    let m = Maker::make;
    println!("{}", m());
}
