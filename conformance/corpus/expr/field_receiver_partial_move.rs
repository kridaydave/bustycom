// kind = "pass"
// stdout = "3 7\nab\nzz 9\n5 1 4\nkk nn\n"
// exit = 0
// ---
// memchr's `FindIter::into_owned` moves one field out of `self` and then reads the
// fields beside it: `finder: self.finder.into_owned()` is the move and
// `pos: self.pos` is the read that follows it, in a struct literal where the
// sibling fields are already gone by value. rustc tracks the move per *place*, so
// every field that did not leave is still readable, and a by-value receiver on a
// field is a move of that field alone.
struct Finder<'a> {
    needle: &'a [u8],
    step: u8,
}

struct FindIter<'a> {
    haystack: &'a [u8],
    finder: Finder<'a>,
    pos: usize,
}

impl<'a> Finder<'a> {
    fn into_owned(self) -> Finder<'static> {
        Finder { needle: b"n", step: self.step }
    }
}

impl<'a> FindIter<'a> {
    fn into_owned(self) -> FindIter<'a> {
        FindIter { haystack: self.haystack, finder: self.finder.into_owned(), pos: self.pos }
    }
}

struct Owned {
    name: String,
    level: u8,
}

impl Owned {
    fn take(self) -> String {
        self.name
    }
}

struct Holder {
    owned: Owned,
    tag: String,
    id: u8,
}

fn main() {
    let it = FindIter { haystack: b"abc", finder: Finder { needle: b"x", step: 3 }, pos: 7 };
    let owned = it.into_owned();
    println!("{} {}", owned.finder.step, owned.pos);

    // A field that owns a buffer leaves the slot cut, so the parent's glue releases
    // the siblings and nothing twice.
    let h = Holder { owned: Owned { name: String::from("ab"), level: 1 }, tag: String::from("zz"), id: 9 };
    let took = h.owned.take();
    println!("{}", took);
    println!("{} {}", h.tag, h.id);

    // A tuple field is a field like any other, and the fields beside it stay.
    let t = (Owned { name: String::from("5"), level: 2 }, 1u8, 4u8);
    let first = t.0.take();
    println!("{} {} {}", first, t.1, t.2);

    // Two fields of one binding, each consumed once, in one statement.
    let pair = Holder { owned: Owned { name: String::from("kk"), level: 3 }, tag: String::from("nn"), id: 2 };
    let a = pair.owned.take();
    let b = pair.tag;
    println!("{} {}", a, b);
}
