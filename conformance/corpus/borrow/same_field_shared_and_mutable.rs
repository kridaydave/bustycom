// kind = "error"
// code = "E0502"
//
// The direction the disjoint-field rule must not take with it: `&s.prestate` and
// `&mut s.prestate` in one call are two references to one place, alive at the
// same moment whatever any later statement does. rustc refuses this in every
// reading of the program, so a build that lets a `&mut` of a sibling field past a
// live `&self` borrow through has to refuse this one too.
//
// The receiver is a field path on a struct repr(Rust) reorders, which is the
// shape the disjoint-field case is written in: the refusal must come from the two
// places overlapping, not from the place walk reading a neighbour's type.
// ---
struct Prestate {
    skips: u32,
    skipped: u32,
}

struct Searcher {
    tag: u128,
}

struct Finder {
    searcher: Searcher,
}

struct It {
    haystack: &'static [u8],
    prestate: Prestate,
    finder: Finder,
}

fn mix(shared: &Prestate, mutable: &mut Prestate) -> u32 {
    mutable.skips += 1;
    shared.skipped + mutable.skips
}

fn main() {
    let mut it = It {
        haystack: b"ab",
        prestate: Prestate { skips: 0, skipped: 0 },
        finder: Finder { searcher: Searcher { tag: 0 } },
    };
    let both = mix(&it.prestate, &mut it.prestate);
    println!("{}", both);
}
