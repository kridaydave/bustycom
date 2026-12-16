// kind = "pass"
// stdout = "Some(2) Some(6) 2 8\n"
// exit = 0
//
// Two borrows of one value in one expression, of **different** fields: a shared
// borrow of the iterator's `finder` (through the two-level path
// `finder.searcher.find`) and a `&mut` of its sibling `prestate`. rustc accepts
// it because the borrowed places are disjoint, and so must this build.
//
// The struct is laid out so repr(Rust) moves a field: `finder` carries a `u128`
// and sorts ahead of the pointer pair, so the field declared second (`prestate`)
// no longer sits at member index one. A place walk that reads the member's type
// by the declared index therefore lands on `haystack` — a `&[u8]` — and calls the
// `&mut` a borrow behind a shared reference, which is the E0596 this case pins.
// This is `memchr`'s `FindIter::next` reduced: `src/memmem/mod.rs:280`.
// ---
struct Prestate {
    skips: u32,
    skipped: u32,
}

struct Searcher {
    tag: u128,
}

impl Searcher {
    fn find(&self, prestate: &mut Prestate, haystack: &[u8], needle: &[u8]) -> Option<usize> {
        prestate.skips += 1;
        prestate.skipped += haystack.len() as u32;
        if haystack.len() < needle.len() {
            None
        } else {
            Some(needle.len())
        }
    }
}

struct Finder<'n> {
    needle: &'n [u8],
    searcher: Searcher,
}

impl<'n> Finder<'n> {
    fn needle(&self) -> &[u8] {
        self.needle
    }
}

struct FindIter<'h, 'n> {
    haystack: &'h [u8],
    prestate: Prestate,
    finder: Finder<'n>,
    pos: usize,
}

impl<'h, 'n> FindIter<'h, 'n> {
    fn step(&mut self) -> Option<usize> {
        let needle = self.finder.needle();
        let haystack = self.haystack;
        let idx = self.finder.searcher.find(&mut self.prestate, haystack, needle)?;
        let pos = self.pos + idx;
        self.pos = pos + needle.len().max(1);
        Some(pos)
    }
}

fn main() {
    let mut it = FindIter {
        haystack: b"xabyab",
        prestate: Prestate { skips: 0, skipped: 0 },
        finder: Finder { needle: b"ab", searcher: Searcher { tag: 0 } },
        pos: 0,
    };
    println!("{:?} {:?} {} {}", it.step(), it.step(), it.prestate.skips, it.pos);
}
