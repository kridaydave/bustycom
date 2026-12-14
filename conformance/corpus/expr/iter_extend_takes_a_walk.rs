// kind = "pass"
// stdout = "4 4 3 4\nabcd\n"
// exit = 0
//
// `Extend` as rustc declares it: a `Vec` and a `String` absorb any
// `IntoIterator`, whatever its item, not only a second container of their own
// type. The
// vector takes a range and the string a walk of chars — the two shapes
// `proc-macro2`'s `extend` bodies hand on (`self.inner.extend(stream.take_inner())`
// and `repr.extend(ch.escape_debug())`), each of which was `E0308 mismatched
// types` or `E0599 no method named extend` before this unit.
// ---
fn main() {
    let mut numbers: Vec<i64> = vec![1, 2];
    numbers.extend(3i64..5);
    println!("{} {} {} {}", numbers.len(), numbers[3], numbers[2], numbers[0] + numbers[2]);

    let mut text = String::new();
    text.push_str("ab");
    text.extend(vec!['c', 'd']);
    println!("{}", text);
}
