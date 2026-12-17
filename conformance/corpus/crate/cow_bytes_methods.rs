// kind = "pass"
// stdout = "owned len 2\nowned empty false\nowned first Some(1)\nowned last Some(2)\nowned sum 3\nborrowed len 2\nborrowed empty false\nborrowed first Some(3)\nborrowed sum 7\nborrowed copy 2\n"
// exit = 0
//
// A `Cow<[u8]>` answers the methods of the bytes it views, in both halves.
//
// `Cow` derefs to its borrowed half, so every method of `[u8]` is reachable
// through it: rustc walks the `Deref` and answers `len`, `is_empty`, `first`,
// `last`, `iter` and `to_vec` on the bytes. This build declared a `Deref` row
// for `Cow<'a, str>` alone, so a byte `Cow` had no row at all and `c.len()` was
// an `E0599` on the enum for a method rustc finds. The row is declared beside
// the text one now, and the method lookup asks the view a dereference hands
// back for the slice's own answers rather than for `len`/`is_empty` alone.
//
// The two halves read different words: an `Owned` `Cow` holds the buffer the
// vector was moved into, a `Borrowed` one the pair it points at. Both are
// printed, because a fix that read only one of them is half a fix. The owned
// vector ends its block before the first row is printed and its bytes still
// answer, which is what "owned" means here.
// ---
use std::borrow::Cow;

fn main() {
    let owned: Cow<[u8]> = Cow::Owned(vec![1u8, 2]);
    println!("owned len {}", owned.len());
    println!("owned empty {}", owned.is_empty());
    println!("owned first {:?}", owned.first());
    println!("owned last {:?}", owned.last());
    let mut sum = 0u8;
    for b in owned.iter() {
        sum += *b;
    }
    println!("owned sum {}", sum);

    let held: Vec<u8> = vec![3u8, 4];
    let borrowed: Cow<[u8]> = Cow::Borrowed(&held[..]);
    println!("borrowed len {}", borrowed.len());
    println!("borrowed empty {}", borrowed.is_empty());
    println!("borrowed first {:?}", borrowed.first());
    let mut bsum = 0u8;
    for b in borrowed.iter() {
        bsum += *b;
    }
    println!("borrowed sum {}", bsum);
    println!("borrowed copy {}", borrowed.to_vec().len());
}
