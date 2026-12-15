// kind = "pass"
// stdout = "taken 1 2\nend\ndrop 1\n"
// exit = 0
//
// The other half of the rule: a pattern that binds a non-`Copy` payload by value
// *does* take it out of the field, and the field's owner must not release it a
// second time. `taken` owns what `s.v` held, so `s` going out of scope at the end
// of `main` prints one `drop 1` and no more — a field left holding the payload
// while the binding also owns it prints two, or frees one buffer twice.
//
// The payload's own `Drop` is the observation: the answer cannot be read off the
// value that was matched, because a copy of it answers the same. Reading `s.n`
// after the move is rustc's partial move — the sibling field is still usable —
// and `s.v` itself is `E0382`, which
// `errors/match_field_place_use_after_move` pins from the other side.
// ---
struct D {
    tag: u64,
}

impl Drop for D {
    fn drop(&mut self) {
        println!("drop {}", self.tag);
    }
}

struct S {
    v: Option<D>,
    n: u64,
}

fn main() {
    let s = S { v: Some(D { tag: 1 }), n: 2 };
    let taken = match s.v { Some(x) => x, None => D { tag: 0 } };
    println!("taken {} {}", taken.tag, s.n);
    println!("end");
}
