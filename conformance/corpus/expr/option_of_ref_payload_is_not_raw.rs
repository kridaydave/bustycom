// kind = "error"
// code = "E0599"
//
// The third of the set: `Pointer` is declared and in scope, and implemented for
// `*const u8` alone, but the payload here is an `&u8` out of `Option<&u8>`. The
// two spellings are two types in rustc (E0599, `for reference `&u8``), and an
// `Option`'s payload is not made a raw pointer by the fold into the
// tag-beside-address shape.
// ---
trait Pointer {
    fn distance(self, origin: Self) -> usize;
}

impl Pointer for *const u8 {
    fn distance(self, origin: *const u8) -> usize {
        self as usize - origin as usize
    }
}

fn view(hay: &[u8]) -> Option<&u8> {
    let mut i = 0;
    while i < hay.len() {
        return Some(&hay[i]);
    }
    None
}

fn main() {
    let hay = [7u8, 2, 9];
    let found = view(&hay).unwrap();
    println!("{}", found.distance(hay.as_ptr()));
}
