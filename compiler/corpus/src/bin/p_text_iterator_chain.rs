// The three text iterators as chain heads: `count`, `collect` and `map` over
// `bytes()`, `chars()` and `char_indices()`. Every line is what rustc prints.

fn main() {
    println!("{}", "héllo".bytes().count());
    let v: Vec<u8> = "abc".bytes().collect();
    println!("{:?}", v);
    let chars: Vec<char> = "héllo".chars().collect();
    println!("{:?}", chars);
    println!("{}", "héllo".chars().count());
    let idx: Vec<(usize, char)> = "éa".char_indices().collect();
    println!("{:?}", idx);
    let upper: Vec<char> = "ab".chars().map(|c| c).collect();
    println!("{:?}", upper);
}
