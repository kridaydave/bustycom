// kind = "pass"
// stdout = "2\n"
// exit = 0
//
// TLDR: a table whose arguments no call in its own scope names takes them from a
// binding in a *nested* scope, so the settling arrives at a `let` and not at an
// `insert`. rustc infers the pair there, and this build holds the same two open
// arguments until the annotation meets them.
//
// The move is what makes it a real case: the inner binding takes the table by
// value, so the annotation is checked against a type the outer line built and the
// table is used afterwards at the type the inner line wrote.
// ---
use std::collections::BTreeMap;

fn main() {
    let versions = BTreeMap::new();
    {
        let mut named: BTreeMap<&str, u32> = versions;
        named.insert("a", 7);
        named.insert("b", 9);
        println!("{}", named.len());
    }
}
