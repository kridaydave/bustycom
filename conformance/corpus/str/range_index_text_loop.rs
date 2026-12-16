// kind = "pass"
// stdout = "ab\n0 b\n1 c\n2 d\n294\n"
// exit = 0
//
// The same receiver in a `for` head: `for c in s[..2].chars()`, and the pair and
// byte walks over a subslice. A `for` loop's text shapes read their receiver
// through one path, and that path took the range index as a value, so all three
// refused where the same expression as an argument compiled.
//
// The pair row is the one that tells a re-sliced walk from a right one: `s[1..]`
// is `bcd`, so its indices are 0, 1, 2 **of the view** and not 1, 2, 3 of the
// text. The byte sum is 97 + 98 + 99.
// ---
fn main() {
    let s = "abcd";
    let mut out = String::new();
    for c in s[..2].chars() {
        out.push(c);
    }
    println!("{}", out);
    for (i, c) in s[1..].char_indices() {
        println!("{} {}", i, c);
    }
    let mut total = 0;
    for b in s[..3].bytes() {
        total = total + b as u32;
    }
    println!("{}", total);
}
