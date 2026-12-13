// kind = "pass"
// stdout = "1 1 1 1\n0 0 0\n"
// exit = 0
//
// One generic `push` body instantiated three times over three element types, and
// twice over the same one. The receiver is a reference - `&mut Vec<T>` - so the
// element reaches the body as the *declaration's* row rather than the
// instantiation's, and a rule that settles the element the first time it is seen
// prints `1 1 1 1` for the wrong reason on the second instantiation. Three widths
// (`u8`, `&str`, `i64`) make a stale element a wrong length or a wrong value
// rather than a lucky pass, and the repeated `i64` pair says the second visit
// does not disturb the first.
// ---
fn push_and_len<T>(v: &mut Vec<T>, a: T) -> usize {
    v.push(a);
    let n = v.len();
    v.clear();
    n
}

fn main() {
    let mut bytes: Vec<u8> = Vec::new();
    let n1 = push_and_len(&mut bytes, 7u8);
    let mut words: Vec<&str> = Vec::new();
    let n2 = push_and_len(&mut words, "seven");
    let mut nums: Vec<i64> = Vec::new();
    let n3 = push_and_len(&mut nums, 70i64);
    let n4 = push_and_len(&mut nums, 71i64);
    println!("{} {} {} {}", n1, n2, n3, n4);
    println!("{} {} {}", bytes.len(), words.len(), nums.len());
}
