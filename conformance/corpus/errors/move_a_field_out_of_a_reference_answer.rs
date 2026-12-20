// kind = "error"
// code = "E0507"
//
// The half of `fmt/a_chain_read_after_a_format_argument.rs` that is a refusal: a
// field **moved** out of a `&Grp` the chain answered. A reference lends its pointee
// and a move would empty storage somebody else still names, which is rustc's
// `E0507`.
//
// This build read the field as a move out of a temporary here — copying the vector's
// words out of the group and zeroing the group's — so `find(..).unwrap().args.len()`
// read a second time printed `0` where rustc prints `3`. The read is now where it
// lies, and the by-value use is refused with the same sentence the bound-reference
// spelling already used, so the two spellings answer one question one way.
// ---
struct Id(u8);

impl PartialEq for Id {
    fn eq(&self, o: &Id) -> bool {
        self.0 == o.0
    }
}

struct Grp {
    id: Id,
    args: Vec<Id>,
}

struct Cmd {
    groups: Vec<Grp>,
}

impl Cmd {
    fn find(&self, x: &Id) -> &Grp {
        self.groups.iter().find(|g| g.id == *x).unwrap()
    }
}

fn main() {
    let cmd = Cmd { groups: vec![Grp { id: Id(4), args: vec![Id(7), Id(8)] }] };
    let x = Id(4);
    let args: Vec<Id> = cmd.find(&x).args;
    println!("{}", args.len());
}
