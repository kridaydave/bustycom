// kind = "pass"
// stdout = "true\n"
// exit = 0
//
// A function item held in a binding and then written into a struct field whose
// type is a `fn`-pointer alias: `let call = prefilter_kind_fallback; Prefilter {
// call, .. }`, which is memchr's `searcher.rs:637`.
//
// The item is not written in the position, so no arm of the expression walk sees
// it: the local's type meets the field's expected type in `expect`, which defers
// a function item (and a closure that captures nothing) so `coerce` writes the
// pointer — the same pair the written form already makes. The signature is
// checked where the deferral is taken, so an item of the wrong shape is still
// rustc's `E0308` rather than an acceptance.
// ---
struct Probe {
    tag: u8,
}

type Handler = unsafe fn(&Probe, &[u8]) -> Option<usize>;

unsafe fn none_of(_probe: &Probe, _haystack: &[u8]) -> Option<usize> {
    None
}

struct Table {
    call: Handler,
}

fn main() {
    let call = none_of;
    let table = Table { call };
    let probe = Probe { tag: 1 };
    let found = unsafe { (table.call)(&probe, b"abc") };
    println!("{}", found.is_none());
}
