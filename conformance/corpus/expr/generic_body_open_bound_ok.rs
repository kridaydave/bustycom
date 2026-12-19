// kind = "pass"
// stdout = "7\ntrue\n3\nowned\n"
// exit = 0
//
// A generic body checked **with its parameters open** — once, against the
// declaration, the way rustc checks it — and every way a declaration can promise
// the `Clone` the body asks of its parameter's item:
//
// * `decl` writes `T: Clone` on the parameter;
// * `via_where` writes it as a `where` predicate, which is folded into the same
//   parameter row;
// * `via_super` writes `T: Show` where `Show: Clone`, so the bound is reached
//   through the supertrait;
// * `decl::<String>` is an item that owns storage, so the body's `cloned` is a
//   second buffer and not a copy of the value.
//
// The neighbour this case exists beside is `generic_body_open_bound_refused`:
// dropping any of those three ways to declare the bound is `E0277` in both
// compilers, and before that case could exist the open check answered *none* of
// them — it could not see a declared bound at all, so a rule that refused the
// missing one would have refused all four of these too.
// ---
fn decl<T: Clone>(o: Option<&T>) -> Option<T> {
    o.cloned()
}

fn via_where<T>(o: Option<&T>) -> Option<T>
where
    T: Clone,
{
    o.cloned()
}

trait Show: Clone {}

#[derive(Clone)]
struct Tagged(u64);

impl Show for Tagged {}

fn via_super<T: Show>(o: Option<&T>) -> Option<T> {
    o.cloned()
}

fn main() {
    let v = 7u64;
    println!("{}", decl::<u64>(Some(&v)).unwrap());
    println!("{}", via_where::<u64>(None).is_none());
    let tagged = Tagged(3);
    println!("{}", via_super::<Tagged>(Some(&tagged)).unwrap().0);
    let owned = String::from("owned");
    println!("{}", decl::<String>(Some(&owned)).unwrap());
}
