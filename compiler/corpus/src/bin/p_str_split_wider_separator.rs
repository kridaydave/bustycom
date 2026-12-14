// `str::split` with a separator that is wider than one byte, and with one that is
// computed rather than written: the walk compares the scalar's own UTF-8 bytes, so
// `"aéb".split('é')` is two parts and a four-byte scalar splits a text too. Every
// segment's byte length is printed beside it, because a split that lands inside a
// scalar answers a segment that is not text at all.
fn main() {
    let dot = '.';
    let mut pieces = "a.b".split(dot);
    println!("{} {}", pieces.next().unwrap(), pieces.next().unwrap());
    let accent = 'é';
    let mut parts = "aébé".split(accent);
    let mut turns = 0;
    while let Some(part) = parts.next() {
        println!("accent {} [{}] {}", turns, part, part.len());
        turns += 1;
    }
    let mut wide = "a😀b😀".split('😀');
    let mut turns = 0;
    while let Some(part) = wide.next() {
        println!("wide {} [{}] {}", turns, part, part.len());
        turns += 1;
    }
    println!("text {}", "h€llo,wörld".split(',').next().unwrap());
}
