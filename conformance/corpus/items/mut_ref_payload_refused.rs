// kind = "error"
// code = "E0658"
// ---
// The `mut ref x` spelling puts the binding's `mut` before the `ref` it belongs to.
// rustc refuses it — `E0658`, "mutable by-reference bindings are experimental" —
// and so does this build, with rustc's own code rather than `BUSTY002`, because the
// spelling is not a surface missing here: it is one rustc declines, and a row that
// compared the two compilers would compare a code this build invented against one
// it did not.
//
// It was a wrong-accept until the checker learned the spelling: the front end read
// `mut` as the binding's own mutability and then `ref`, so the program below
// compiled as a shared borrow, printed the right answer and freed cleanly — a
// program rustc rejects, accepted in silence with the author's `mut` dropped. Both
// compilers refuse it now, so nothing about the program runs and the row pins the
// code rather than an output.
//
// The payload position is the one that matters: `ref mut x` beside it is the
// spelling this build *does* implement — it is a mutable borrow of the matched
// place, and `ref_payload_mut_refused.rs` binds one in a `match` arm — while the
// two spellings are one keyword apart and mean different things.
struct Sink {
    bytes: Box<[u8]>,
    tag: u8,
}

fn main() {
    let raw: &[u8] = &[1u8, 2, 3];
    let sink = Sink { bytes: Box::from(raw), tag: 7 };
    let Sink { bytes: mut ref b, tag: ref t } = sink;
    println!("{} {} {}", b.len(), *t, sink.tag);
}
