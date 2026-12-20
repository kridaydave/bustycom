// kind = "pass"
// stdout = "n=3\ndrop 4\ndrop 1\ndrop 2\ndrop 3\nc=3\ndrop 4\ndrop 1\ndrop 2\ndrop 3\ndrop 4\nmoved=3\nowned=2\nown 8\ndrop 8\ndrop 5\ndrop 6\nend\ndrop 1\ndrop 2\ndrop 3\n"
// exit = 0
//
// A field of a **temporary** read through a method's receiver is a borrow, so the
// temporary keeps the field and releases its fields in declaration order at the end
// of the statement: `n=3` is followed by `drop 4` — the `id` field — and only then
// by the three `args` elements. Reading it as a move copied the vector's words into
// a temporary of the statement's own and released them first, so this case printed
// `drop 1 drop 2 drop 3 drop 4` on master.
//
// The neighbours say which reads are which. `c=3` goes through a method on the
// temporary itself. `moved=3` is the move rustc does allow — a field taken out of a
// temporary whose type is not `Drop` — and the `drop 4` before it is the parent's
// remaining field released where the statement ends; the moved vector's elements
// go with the binding after `end`. `own 8` is a parent with a destructor of its
// own, run before its fields: master refused that read with `E0509`, which belongs
// to the by-value move and not to a borrow.
//
// The buffers are invisible to stdout: `tests/temporary_field_read_release.rs` runs
// the same shapes under valgrind, and a releasing copy of a field the temporary
// still owns is a `free` of memory the parent gives back.
// ---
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
    println!("n={}", make().args.len());
    println!("c={}", make().count());
    let moved = make().args;
    println!("moved={}", moved.len());
    println!("owned={}", make_owned().args.len());
    println!("end");
}
