// kind = "pass"
// stdout = "6\n[97, 98, 99]\n['h', 'é', 'l', 'l', 'o']\n5\n[(0, 'é'), (2, 'a')]\n['a', 'b']\n"
// exit = 0
//
// A shipped text iterator is a chain's head. Before this, `bytes()`/`chars()`/
// `char_indices()` answered a value and nothing else: a consumer on one was
// `no method named count`, because the chain classifier knew only a slice, a
// vector and a range. The head is now the value's own cursor, stepped by the
// type's `next()`, so every adapter and consumer applies to the item.
//
// The pair row is the one that tells a right answer from a plausible one: in
// `éa` the `a` carries byte offset 2, where a scalar count would say 1.
//
// Every line is what rustc prints.
// ---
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
