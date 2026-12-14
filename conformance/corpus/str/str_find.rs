// kind = "pass"
// stdout = "some 6\nnone\nsome 0\nsome 0\nnone\nsome 1\nsome 4\nsome 2\nhits=3\n"
// exit = 0
//
// `str::find(p)`: the byte index of the first occurrence of the pattern, or
// `None`. The rows are the first hit, a miss, a hit at zero, the empty pattern
// found at zero (rustc's rule), a pattern longer than the text, a `String`
// receiver (as a place) with both a `char` and a `&str` pattern, and a `find`
// inside a walk over `split`, which is the shape a parser writes.
//
// The miss arm is the one a wrong lowering gets wrong: a `find` that answered 0
// for `None`, or that read the payload without the tag, would print `Some` where
// rustc prints `None` — and a text that does not contain the pattern is a
// different code path from one that does.
// ---
fn main() {
    let s = "hello world hello";
    show(s.find("world"));
    show(s.find('z'));
    show(s.find("hello"));
    show(s.find(""));
    show(s.find("hello world hello!"));

    let owned = String::from("a.b.c");
    show(owned.find('.'));
    show(owned.find("c"));
    show(owned.find("b"));

    let mut hits = 0;
    let mut it = s.split(' ');
    while let Some(piece) = it.next() {
        match piece.find('o') {
            Some(_) => hits += 1,
            None => {}
        }
    }
    println!("hits={}", hits);
}

fn show(found: Option<usize>) {
    match found {
        Some(at) => println!("some {}", at),
        None => println!("none"),
    }
}
