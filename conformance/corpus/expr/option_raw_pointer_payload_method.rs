// kind = "pass"
// stdout = "1\n2\nnone\n"
// exit = 0
//
// An `Option<*const T>` payload is a raw pointer, not a reference: `unwrap`,
// `?` and a `Some(p)` pattern all hand back the `*const T` the source wrote.
// The trait below is implemented for `*const u8` and for nothing else, so the
// call resolves only if the payload kept its spelling — memchr's
// `Finder::find` (`Some(found.distance(hstart))` after `find_raw(..)?`). The
// `Some(p)` arm hands `p` to a `*const u8` parameter for the same reason: `*p`
// reads through a `&u8` too, and a case that dereferences the binding cannot see
// the difference it exists to catch.
// ---
trait Pointer {
    fn distance(self, origin: Self) -> usize;
}

impl Pointer for *const u8 {
    fn distance(self, origin: *const u8) -> usize {
        self as usize - origin as usize
    }
}

fn first_byte(hay: &[u8], want: u8) -> Option<*const u8> {
    let mut i = 0;
    while i < hay.len() {
        if hay[i] == want {
            return Some(hay.as_ptr().wrapping_add(i));
        }
        i += 1;
    }
    None
}

fn deref(p: *const u8) -> u8 {
    unsafe { *p }
}

fn offset_of(hay: &[u8], want: u8) -> Option<usize> {
    let found = first_byte(hay, want)?;
    Some(found.distance(hay.as_ptr()))
}

fn main() {
    let hay = [7u8, 2, 9];
    println!("{}", offset_of(&hay, 2).unwrap());
    match first_byte(&hay, 2) {
        Some(p) => println!("{}", deref(p)),
        None => println!("none"),
    }
    match offset_of(&hay, 5) {
        Some(_) => println!("some"),
        None => println!("none"),
    }
}
