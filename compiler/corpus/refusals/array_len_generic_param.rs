// An array length written as a generic parameter's associated constant. The value
// exists only once the parameter is instantiated, and rustc refuses the item itself
// ("generic parameters may not be used in const operations") rather than deferring
// the length, so this build refuses it by name at the same place.
trait Int {
    const M: usize;
}

impl Int for u8 {
    const M: usize = 3;
}

fn sized<I: Int>() -> usize {
    let a: [u8; I::M] = [0; 3];
    a.len()
}

fn main() {
    println!("{}", sized::<u8>());
}
