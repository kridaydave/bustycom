// kind = "pass"
// stdout = "5\n3 104\n2\n"
// exit = 0
//
// `core::str::Bytes` is a value, and a value is what a generic consumer takes: a
// function bounded by `Iterator` with its `Item` pinned to `u8` accepts
// `text.bytes()` only if the type is an iterator, which it was not — the bound
// read `Bytes: Iterator is not satisfied` where rustc compiles it. The second half
// is rustc's `ExactSizeIterator::len` over the same type: a byte step consumes
// exactly one byte, so the count left is the text length minus the step, and it
// steps down `3` then `2` while the first byte of `he-acute` is `104`.
//
// Every line is what rustc prints. A `for` loop over `text.bytes()` already walked
// the inherent step, so what this case pins is the type answering a bound rather
// than only a loop.
// ---
fn count_bytes<I: Iterator<Item = u8>>(it: I) -> usize {
    let mut n = 0;
    for _b in it {
        n += 1;
    }
    n
}

fn main() {
    println!("{}", count_bytes("hello".bytes()));
    let mut it = "hé".bytes();
    println!("{} {}", it.len(), it.next().unwrap());
    println!("{}", it.len());
}
