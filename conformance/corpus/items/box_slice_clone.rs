// kind = "pass"
// stdout = "3 3 2 9\n[1, 9, 3]\nhello hello\n3 3\n3 1\ndone\n"
// exit = 0
//
// A box of an *unsized* pointee: `Box<[u8]>`'s `Clone` and its `Debug`, and the two
// other spellings of that box beside them — `Box<str>` and a derived `Clone` over an
// enum whose owning variant holds a boxed slice. rustc answers all of them:
// `impl<T: Clone> Clone for Box<T>` reaches `Box<[T]>` through `[T]: Clone`,
// `impl Clone for Box<str>` is written by hand because `str` is not `Clone`,
// `impl<T: Debug> Debug for Box<T>` reaches `[T]`'s own impl, and a `Box<dyn Trait>`
// is *not* cloneable for the same reason the hand row exists (`dyn Trait: Clone`
// does not hold). This build answered `Box<str>` before this case and neither the
// boxed slice's clone (`E0599`, no row found) nor its debug (`BUSTY002`, a box was
// not a formatting subject).
//
// **The first line is what tells a clone from an alias.** The clone's element is
// written to 9 and the original still reads 2 (`3 3 2 9`); a row that copied the
// pointer would print `3 3 9 9` and leave two owners of one block, which the writes
// make visible without an address — printing an address is not a surface this build
// has.
//
// The enum is memchr's `Imp<'a>` behind `CowBytes::into_owned`, and it is here in
// that shape because the derive is a second route to the same lookup: `clone_value`
// writes `Box::new((*self.0).clone())` for a boxed field, which names a
// `Box<Box<[u8]>>` and derefs an unsized value, so the derive needed its own arm
// beside the call. Both routes answer the same bytes.
//
// The second line is the same family one trait over, and it is what memchr asks
// next: `#[derive(Clone, Debug)]` on the enum is one derive for both, so a `Clone`
// that answers while `Debug` refuses moves nothing. rustc reaches it through
// `impl<T: Debug> Debug for Box<T>` and `[T]`'s own impl, and the element list is
// the pointee's — `[1, 9, 3]`, which is also the line the write above made visible.
//
// `Box<[T]>` copies its elements' bytes and has no per-element clone to call, so a
// slice whose element owns storage (`Box<[String]>`) is refused by name rather than
// copied into two owners — `compiler/crates/busty-driver/tests/box_clone_unsized.rs`
// pins that sentence.
//
// The two `Box<str>` blocks leak: this build emits no release for a boxed string
// (BUST-625's handoff records it), so the text is cloned correctly and neither copy
// is freed. Valgrind over this program reports exactly those two blocks lost and no
// errors; the boxed slices' four blocks are freed once each.
// ---
#[derive(Clone)]
enum Imp<'a> {
    Borrowed(&'a [u8]),
    Owned(Box<[u8]>),
}

fn main() {
    let a = [1u8, 2, 3];
    let b: Box<[u8]> = Box::from(&a[..]);
    let mut c = b.clone();
    c[1] = 9;
    println!("{} {} {} {}", b.len(), c.len(), b[1], c[1]);
    println!("{:?}", c);
    let s: Box<str> = Box::from("hello");
    let t = s.clone();
    println!("{} {}", &*s, &*t);
    {
        let owned: Imp = Imp::Owned(Box::from(&a[..]));
        let copied = owned.clone();
        match copied {
            Imp::Owned(v) => println!("{} {}", v.len(), v[2]),
            Imp::Borrowed(_) => println!("borrowed"),
        }
        let view: Imp = Imp::Borrowed(&a[..]);
        let again = view.clone();
        match again {
            Imp::Owned(_) => println!("owned"),
            Imp::Borrowed(v) => println!("{} {}", v.len(), v[0]),
        }
    }
    println!("done");
}
