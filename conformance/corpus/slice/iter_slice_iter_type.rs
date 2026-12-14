// kind = "pass"
// stdout = "60 60 0 60 9\n"
// exit = 0
//
// `core::slice::Iter` is a type a program can name, hold, hand to a function and
// step. The four walks below separate the paths: a `for` head, a hand-written
// `loop { match it.next() }` (which is what `RcVec::iter` and syn's `Punctuated`
// write), the `len` a caller reads to know what is left — nought once the walk is
// spent — and an array's view, whose element is a different width. A compiler that
// materialised a copy of the sequence instead would pass the sums but fail the
// named type; one that never advanced `at` prints the first element twice.
// ---
fn first_of(it: &mut core::slice::Iter<u32>) -> u32 {
    let mut total = 0u32;
    while it.len() > 0 {
        total += *it.next().unwrap();
    }
    total
}

fn main() {
    let v = vec![10u32, 20, 30];
    let mut looped = 0u32;
    for x in v.iter() {
        looped += *x;
    }
    let s: &[u32] = &v[..];
    let mut it = s.iter();
    let mut stepped = 0u32;
    loop {
        match it.next() {
            Some(x) => stepped += *x,
            None => break,
        }
    }
    let left = it.len();
    let mut again = v.iter();
    let walked = first_of(&mut again);
    let arr = [4u32, 5];
    let mut seen = 0u32;
    for x in arr.iter() {
        seen += *x;
    }
    println!("{} {} {} {} {}", looped, stepped, left, walked, seen);
}
