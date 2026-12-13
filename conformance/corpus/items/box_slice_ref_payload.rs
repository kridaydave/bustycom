// kind = "pass"
// stdout = "4 30 7\n4 7\n4 10 9\n4 4 10\n"
// exit = 0
// ---
// A payload bound through `ref` is the field's borrow, not a copy of it, and the
// value it was read out of still frees it. The scrutinee is taken by value here
// because edition 2024 refuses an explicit `ref` inside an implicitly-borrowing
// pattern: `match imp` over an owned `Imp` is the shape a crate's own `cow.rs`
// writes, and `Imp::Owned(ref x) => …` reads the two-word box in place.
//
// Three positions bind through `ref`, because the arm that builds the borrow is
// per pattern shape and one of them proves only itself: an enum payload, a struct
// field, and a tuple element. The second line reads the box again *after* the
// borrows are bound — the borrow took the field, not the value — and the last line
// hands another owned `Imp` to a function whose arm borrows the payload, so the
// box that arm borrowed is the one that has to be released. The release is what
// the allocator battery beside this case proves: eleven allocations, eleven frees,
// nothing in use at exit.
struct Sink {
    bytes: Box<[u8]>,
    tag: u8,
}

enum Imp<'a> {
    Borrowed(&'a [u8]),
    Owned(Box<[u8]>),
}

fn owned_len(imp: Imp<'_>) -> usize {
    match imp {
        Imp::Borrowed(b) => b.len(),
        Imp::Owned(ref x) => x.len(),
    }
}

fn owned_second(imp: Imp<'_>) -> u8 {
    match imp {
        Imp::Borrowed(b) => b[0],
        Imp::Owned(ref x) => x[1],
    }
}

fn main() {
    let raw: &[u8] = &[10u8, 20, 30, 40];
    let sink = Sink { bytes: Box::from(raw), tag: 7 };
    let Sink { bytes: ref b, tag: ref t } = sink;
    println!("{} {} {}", b.len(), b[2], *t);
    println!("{} {}", sink.bytes.len(), sink.tag);
    let pair: (Box<[u8]>, u8) = (Box::from(raw), 9u8);
    let (ref p, ref n) = pair;
    println!("{} {} {}", p.len(), p[0], *n);
    println!("{} {} {}", pair.0.len(), owned_len(Imp::Owned(Box::from(raw))), owned_second(Imp::Borrowed(raw)));
}
