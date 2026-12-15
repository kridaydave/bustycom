// kind = "pass"
// stdout = "0\nnone\ntrue\n"
// exit = 0
//
// `Option<*const T>` keeps its own type: the payload of a `find_raw`-shaped return
// is a `*const u8`, so it reaches `impl<T> Pointer for *const T` and can be cast.
// Before the raw-pointer element row the payload was `&u8`, and `memchr`'s
// `found.distance(hstart)` was `E0599 no method named distance found for u8`.
// ---
trait Pointer {
    fn distance(self, origin: Self) -> usize;
}

impl<T> Pointer for *const T {
    fn distance(self, origin: *const T) -> usize {
        self as usize - origin as usize
    }
}

fn find_raw(hay: *const u8, needle: *const u8) -> Option<*const u8> {
    if hay == needle {
        Some(hay)
    } else {
        None
    }
}

fn find(hay: &[u8], needle: &[u8]) -> Option<usize> {
    let start = hay.as_ptr();
    let found = find_raw(start, needle.as_ptr())?;
    Some(found.distance(start))
}

fn main() {
    let hay = b"abcd";
    match find(hay, hay) {
        Some(d) => println!("{}", d),
        None => println!("none"),
    }
    match find(hay, b"zz") {
        Some(d) => println!("{}", d),
        None => println!("none"),
    }
    let word = 7u16;
    let p: *const u16 = &word;
    let o: Option<*const u16> = Some(p);
    match o {
        Some(q) => println!("{}", q as usize > 0),
        None => println!("none"),
    }
}
