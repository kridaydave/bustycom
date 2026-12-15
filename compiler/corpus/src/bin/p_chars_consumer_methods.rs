// The consumers rustc provides on `Iterator` over the text iterators: `count`,
// `last` and `nth` on `Chars`, `size_hint` on `Bytes`. Every line is what rustc
// prints.

fn main() {
    println!("{}", "héllo".chars().count());
    println!("{:?}", "héllo".chars().last());
    println!("{:?}", "héllo".chars().nth(1));
    let mut b = "héllo".bytes();
    println!("{:?}", b.size_hint());
    b.next();
    println!("{:?}", b.size_hint());
}
