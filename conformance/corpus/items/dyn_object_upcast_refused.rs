// kind = "refuse"
// code = "BUSTY002"
// stdout = "1\n"
// exit = 0
// phrase = "an upcast from one trait object to another"
//
// A `&dyn Child` where a `&dyn Parent` is wanted is rustc's trait upcast, and rustc
// runs it and prints `1`. This build refused it with the wrong answer for a while:
// the pair was retyped as it stood, so the call read `Parent::p`'s slot number out
// of `Child`'s table — and `walk_vtable_methods` puts the child's own methods
// first, so the call ran `Child::c` and printed `2`.
//
// The upcast is legal in rustc and needs a table in the *parent's* slot order, which
// is a table built where the concrete type is known; an object type has erased it.
// So it is refused by name until that second table exists — see the notes on
// `restates_as_an_object` — rather than answered with either number.
// ---
trait Parent {
    fn p(&self) -> i64;
}

trait Child: Parent {
    fn c(&self) -> i64;
}

struct S;

impl Parent for S {
    fn p(&self) -> i64 {
        1
    }
}

impl Child for S {
    fn c(&self) -> i64 {
        2
    }
}

fn use_parent(value: &dyn Parent) -> i64 {
    value.p()
}

fn main() {
    let s = S;
    let child: &dyn Child = &s;
    println!("{}", use_parent(child));
}
