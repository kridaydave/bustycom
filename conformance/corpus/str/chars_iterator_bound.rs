// kind = "pass"
// stdout = "5\nh\né\nl\nl\no\n"
// exit = 0
//
// `core::str::Chars` is a value a generic consumer takes: a function bounded by
// `Iterator` with its `Item` pinned to `char` accepts `text.chars()` only if the
// type is an iterator, which it was not — the bound read
// `Chars: Iterator is not satisfied` where rustc compiles it. A `for` loop over
// `chars()` already walked the inherent step, so the case prints both: the bound
// accepting the value, and the loop it always accepted.
//
// Every line is what rustc prints.
// ---
fn count_chars<I: Iterator<Item = char>>(it: I) -> usize {
    let mut n = 0;
    for _c in it {
        n += 1;
    }
    n
}

fn main() {
    println!("{}", count_chars("héllo".chars()));
    for c in "héllo".chars() {
        println!("{}", c);
    }
}
