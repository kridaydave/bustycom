// kind = "pass"
// stdout = "3 2 9\n0\n"
// exit = 0
//
// A trait impl whose self type is a **slice** — `impl<A> Elems for [A]`, and a
// concrete `impl Bytes for [u8]`. The header is a template a call settles, the way
// `impl<A> Mk for Vec<A>` is: the element binds `A` from the receiver, and the body
// is checked at the instantiation the call asks for. `impl<T> Serialize for [T]`
// is serde_core's own header and is what this shape is for.
//
// The receiver is the part that had no representation: this build spells `&[T]`
// as the two-word pair (`Ty::Slice`), so `&self` in a slice impl is *that pair*
// rather than a reference to it — the rule `impl Display for str` already follows.
// Before this, `self` was `&&[T]`, and neither spelling could read its own
// receiver at all (`E0599` on `self.len()`); mapping the receiver onto the slice
// without handing the value over as it stands printed the pair's *address* as a
// length instead.
//
// Both impls are here because they are two different registrations: the open one
// settles its element per call, the concrete one meets only `[u8]`.
// ---
trait Elems {
    fn count(&self) -> usize;
    fn head(&self) -> usize;
}

impl<A> Elems for [A] {
    fn count(&self) -> usize {
        self.len()
    }
    fn head(&self) -> usize {
        0
    }
}

trait Bytes {
    fn last_byte(&self) -> u8;
}

impl Bytes for [u8] {
    fn last_byte(&self) -> u8 {
        self[self.len() - 1]
    }
}

fn main() {
    let bytes: Vec<u8> = vec![7, 8, 9];
    let words: Vec<i64> = vec![4, 5];
    let b: &[u8] = &bytes;
    let w: &[i64] = &words;
    println!("{} {} {}", b.count(), w.count(), b.last_byte());
    println!("{}", b.head());
}
