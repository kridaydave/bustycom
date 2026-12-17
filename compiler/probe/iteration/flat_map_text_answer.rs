// `flat_map` over text: each item is a `String` and the closure answers its
// `chars()`, which is how every "split into characters" pass over a word list is
// written. rustc prints `['a', 'b', 'c', 'd']` and the character count `4`.
//
// This build still refuses twice over: `chars()` written as a *value* — not in a
// `for` head — is `BUSTY002` "`chars()` outside a `for` loop", and the closure
// therefore never reaches the sequence `flat_map` walks. The program is the record
// of that wall, beside `flat_map_shapes.rs`, which is the same adaptor over
// sequences and agrees today.
fn main() {
    let words: Vec<String> = vec![String::from("ab"), String::from("cd")];
    let chars: Vec<char> = words.iter().flat_map(|w| w.chars()).collect();
    println!("{:?}", chars);
    let total: usize = words.iter().flat_map(|w| w.chars()).count();
    println!("{}", total);
}
