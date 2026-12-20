// A field of a temporary read through a method's receiver is a **borrow**: the
// temporary keeps the field and releases its fields in declaration order where the
// statement ends. The reported shape — `Id` with a destructor, a `Grp` that owns a
// `Vec<Id>` — printed `drop 1 drop 2 drop 3 drop 4` on master where rustc prints
// `drop 4 drop 1 drop 2 drop 3`, because the read copied the vector's words into a
// temporary of the statement's own and released them before the parent's glue ran.
//
// The neighbours decide which reads are which, and each prints its own line: a
// method on the temporary itself, the same field taken by value (the move rustc
// allows on a parent that is not `Drop`, with the parent's remaining field released
// at the statement's end), a parent with a destructor of its own — refused `E0509`
// on master for a read rustc borrows — and a named binding, which was already right
// and must stay so.
//
// This is a program, not a row, because it is the shape `corpus_diff` compares
// against a live `rustc`: it needs no recorded bytes to stay honest. The release is
// pinned off stdout by `tests/temporary_field_read_release.rs`, where valgrind reads
// the allocator's accounting.

struct Id(u8);

impl Drop for Id {
    fn drop(&mut self) {
        println!("drop {}", self.0);
    }
}

struct Grp {
    id: Id,
    args: Vec<Id>,
}

impl Grp {
    fn count(&self) -> usize {
        self.args.len()
    }

    fn first(&self) -> u8 {
        self.args.len() as u8
    }
}

struct Owned {
    id: Id,
    args: Vec<Id>,
}

impl Drop for Owned {
    fn drop(&mut self) {
        println!("own {}", self.id.0);
    }
}

fn make() -> Grp {
    Grp { id: Id(4), args: vec![Id(1), Id(2), Id(3)] }
}

fn make_owned() -> Owned {
    Owned { id: Id(8), args: vec![Id(5), Id(6)] }
}

fn main() {
    // The reported shape: a field of a temporary read through a method's receiver.
    println!("len={}", make().args.len());
    // The receiver is the temporary itself.
    println!("count={}", make().count());
    // Two reads in one statement, each its own temporary.
    println!("pair={} {}", make().args.len(), make().first());
    // The move rustc allows: the parent is not `Drop`, so the field leaves it.
    let moved = make().args;
    println!("moved={}", moved.len());
    // A parent with a destructor of its own: its `drop` runs before its fields.
    println!("owned={}", make_owned().args.len());
    // A named binding, which never moved anything.
    let bound = make();
    println!("bound={}", bound.args.len());
    println!("end");
}
