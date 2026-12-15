// kind = "pass"
// stdout = "65534 65535 2\n9\n2\n3\n"
// exit = 0
//
// `Box::from([T; N])` is a box of the array, not a boxed slice: the length is the
// array's own, so the value is what `Box::new([T; N])` builds and `masks[i]` reads
// `(*masks)[i]`. Before the arms that made this work, the first line was
// `BUSTY002 Box::from of a [{integer}; 256]: a borrowed slice (&[T]) is the one
// source this build copies` and, once that was answered, indexing the box was
// "only an array, a slice and a vector have an index". `memchr`'s `shiftor` writes
// both on one line.
// ---
struct Finder {
    masks: Box<[u16; 256]>,
    needle_len: usize,
}

fn make(needle: &[u8]) -> Option<Finder> {
    let needle_len = needle.len();
    let mut searcher = Finder { masks: Box::from([!0; 256]), needle_len };
    let mut i = 0usize;
    while i < needle.len() {
        let b = needle[i];
        searcher.masks[usize::from(b)] = searcher.masks[usize::from(b)] & !(1u16 << i);
        i += 1;
    }
    Some(searcher)
}

fn main() {
    let f = make(b"ab").unwrap();
    println!("{} {} {}", f.masks[97], f.masks[0], f.needle_len);
    let b: Box<[u16; 4]> = Box::from([9u16; 4]);
    println!("{}", b[2]);
    let s: Box<str> = Box::from("hi");
    println!("{}", s.len());
    let src = [1u8, 2, 3];
    let sl: Box<[u8]> = Box::from(&src[..]);
    println!("{}", sl.len());
}
