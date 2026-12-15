// `str::Bytes` as an `Iterator<Item = u8>` a bound accepts, and `len()` stepping
// down as the walk consumes bytes. Every line is what rustc prints.

fn count_bytes<I: Iterator<Item = u8>>(it: I) -> usize {
    let mut n = 0;
    for _b in it {
        n += 1;
    }
    n
}

fn main() {
    println!("{}", count_bytes("hello".bytes()));
    let mut it = "hé".bytes();
    println!("{} {}", it.len(), it.next().unwrap());
    println!("{}", it.len());
}
