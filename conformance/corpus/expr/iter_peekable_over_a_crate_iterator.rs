// kind = "pass"
// stdout = "peek 7\nnext 7\npeek 8\nnext 8\nend\n"
// exit = 0
//
// `csv 1.4.0`'s shape, reduced: a `Peekable` held in a struct field over an
// iterator the crate itself wrote. `peek` reads the next item without taking it,
// so the `next` after it hands that same item back — printed per turn, because a
// `peek` that consumed would print `7 8 8` here and rustc prints `7 7 8`.
// `peekable()` is the identity in this build: the sequence a chain materialises
// still holds every element until `next` takes one off the front.
// ---
struct Bytes<'a> {
    v: &'a [u8],
    i: usize,
}

impl<'a> Bytes<'a> {
    fn new(v: &'a [u8]) -> Bytes<'a> {
        Bytes { v: v, i: 0 }
    }
}

impl<'a> Iterator for Bytes<'a> {
    type Item = &'a u8;

    fn next(&mut self) -> Option<&'a u8> {
        if self.i >= self.v.len() {
            return None;
        }
        let x = &self.v[self.i];
        self.i += 1;
        Some(x)
    }
}

struct Reader<'a> {
    it: core::iter::Peekable<Bytes<'a>>,
}

impl<'a> Reader<'a> {
    fn new(v: &'a [u8]) -> Reader<'a> {
        Reader { it: Bytes::new(v).peekable() }
    }
}

fn main() {
    let data: &[u8] = &[7, 8];
    let mut r = Reader::new(data);
    while let Some(x) = r.it.peek() {
        println!("peek {}", x);
        match r.it.next() {
            Some(y) => println!("next {}", y),
            None => println!("end"),
        }
    }
    println!("end");
}
