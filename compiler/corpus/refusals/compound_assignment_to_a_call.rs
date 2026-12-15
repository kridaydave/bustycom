// Refused by name. (rustc compiles this: the place is evaluated once.)
//
// A compound assignment whose *base* is a temporary: the index can be bound once,
// but `make()` sits under the place as well, so the desugaring `a[i] op= b` to
// `a[i] = a[i] op b` would call it twice where rustc calls it once. The index-only
// shape is a program now (`src/bin/p_compound_assign_call_index.rs`); this row is
// what that binding still cannot reach.
fn make() -> [u64; 2] {
    [1, 2]
}

fn main() {
    let mut calls = 0;
    make()[{
        calls += 1;
        1
    }] += 10;
    println!("{}", calls);
}
