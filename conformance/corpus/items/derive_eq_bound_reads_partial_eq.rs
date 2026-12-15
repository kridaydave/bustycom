// kind = "pass"
// stdout = "true\n"
// exit = 0
//
// The other way `Eq` is satisfied: both derived, and the trait used where `Eq`
// is the bound rather than where it is the impl. `same` takes `T: Eq` and
// compares two `&T`, which is `PartialEq`'s `eq` reached through `Eq`'s promise —
// so this row fails if `Eq` is a bare marker with nothing above it, which is what
// the shipped table carried before `Eq: PartialEq` was declared.
// ---
fn same<T: Eq>(a: &T, b: &T) -> bool {
    a == b
}

#[derive(Eq, PartialEq)]
struct Tag {
    name: u8,
}

fn main() {
    println!("{}", same(&Tag { name: 1 }, &Tag { name: 1 }));
}
