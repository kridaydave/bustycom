// kind = "pass"
// stdout = "[MixedUP]\n[This]\n[is]\n[File]\n1\n"
// exit = 0
// ---
// heck 0.5.0's `transform` cuts a sentence into words with a *closure* pattern:
// `s.split(|c: char| !c.is_alphanumeric())`, every word a slice of the input
// between two boundaries the predicate names. The mechanism is the predicate form
// of `str::split` — a `FnMut(char) -> bool` asked one character at a time — read
// through `char::is_alphanumeric`, which answers from the character's Unicode
// class and not from a byte table, so `é` is a word character and `_` is not.
fn main() {
    let s = "MixedUP This_is File";
    for word in s.split(|c: char| !c.is_alphanumeric()) {
        println!("[{}]", word);
    }
    let t = "aéb";
    let mut n = 0;
    for word in t.split(|c: char| !c.is_alphanumeric()) {
        if word.len() > 0 {
            n += 1;
        }
    }
    println!("{}", n);
}
