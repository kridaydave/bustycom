// kind = "pass"
// stdout = "3 2\n"
// exit = 0
//
// The shape memchr's `CowBytes::into_owned` is: a newtype over an enum whose
// variants hold a borrow and a `Box<[u8]>`, taken by value and matched, so the enum
// is moved out of the field it lives in and each variant's payload out of the enum.
// The boxed slice is the two-word pair a cut leaves as a null block of length zero,
// and the length printed is the one the moved binding carries.
// ---
enum Imp<'a> {
    Borrowed(&'a [u8]),
    Owned(Box<[u8]>),
}

struct CowBytes<'a>(Imp<'a>);

impl<'a> CowBytes<'a> {
    fn into_owned(self) -> Box<[u8]> {
        match self.0 {
            Imp::Borrowed(b) => Box::from(b),
            Imp::Owned(b) => b,
        }
    }
}

fn main() {
    let a: [u8; 3] = [1, 2, 3];
    let owned = CowBytes(Imp::Owned(Box::from(&a[..])));
    let b: [u8; 2] = [4, 5];
    let borrowed = CowBytes(Imp::Borrowed(&b[..]));
    let one = owned.into_owned();
    let two = borrowed.into_owned();
    println!("{} {}", one.len(), two.len());
}
