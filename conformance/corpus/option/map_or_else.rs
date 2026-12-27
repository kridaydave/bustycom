// kind = "pass"
// stdout = "default none\n7\ndefault some 3\n5\n"
// exit = 0
// ---
// `Option::map_or_else(d, f)`: `f(payload)` where the option holds one and `d()`
// where it does not. Unlike `map_or`, the default is a closure and runs only on
// the `None` arm — the first two lines show `note` printing only for the `None`
// call — and the default may be a function item. syn writes
// `iter.next().map_or_else(Span::call_site, |t| t.span())`.
fn note() -> u64 {
    println!("default none");
    7
}

fn twice(x: u64) -> u64 {
    x * 2
}

fn main() {
    let some = Some(3u64);
    let none: Option<u64> = None;
    println!("{}", none.map_or_else(note, |x| x + 100));
    println!("default some {}", some.map_or_else(note, twice) / 2);
    let n: Option<u64> = None;
    println!("{}", n.map_or_else(|| 5u64, |x| x + 1));
}
