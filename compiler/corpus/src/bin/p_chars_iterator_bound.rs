// `Chars` through a bound pinned to `char`, and through the loop it already
// walked. Every line is what rustc prints.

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
