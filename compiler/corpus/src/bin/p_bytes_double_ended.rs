// `str::Bytes` walked from the back: `next_back` over `"aé"` and a `rev()` of
// `"abc"`. Every line is what rustc prints.

fn main() {
    let mut b = "aé".bytes();
    println!("{:?}", b.next_back());
    println!("{:?}", b.next());
    println!("{:?}", b.next_back());
    println!("{:?}", b.next_back());
    for x in "abc".bytes().rev() {
        print!("{} ", x);
    }
    println!("");
}
