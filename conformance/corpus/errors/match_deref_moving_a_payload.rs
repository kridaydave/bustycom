// kind = "error"
// code = "BUSTY002"
// rustc_codes = ["E0507"]
//
// The neighbour of `pattern/match_deref_reads_the_place.rs`: the same `match
// *k` over a reference, with one arm bound **by value** to a payload that owns a
// `String`. rustc refuses it with E0507 — the borrow promises the storage stays
// where it is — and this build refuses the read by name, as it refuses every
// value read through a reference.
//
// The match is allowed to name the place and this shape is refused once the arms
// are checked, so the refusal is still here for exactly the programs that take
// something: a build that dropped it would print a `String` the borrower frees
// again.
// ---
enum Kind {
    Message(String),
    End,
}

fn take(k: &Kind) -> String {
    match *k {
        Kind::Message(s) => s,
        Kind::End => String::new(),
    }
}

fn main() {
    let k = Kind::Message(String::from("x"));
    println!("{}", take(&k));
}
