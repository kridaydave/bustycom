// kind = "pass"
// stdout = "1\n"
// exit = 0
//
// A parameter inferred from an element that is a tuple with the parameter in its
// first slot: `take(v)` at `v: Vec<(u8, u8)>` settles `T` from the argument's
// element. This row was a refusal on master, and the wall it named was honest —
// the enumerating element predicate could only see that the element *was* a tuple,
// not what the tuple held, so the call was refused by the name of what was missing
// ("a type parameter inferred from a vector, slice or array element") rather than
// reported as two identical types differing. `unify_elem` joins two tuple rows the
// way it joins two instances, so the inference happens and the program is rustc's.
// ---
fn take<T>(v: Vec<(T, u8)>) -> usize {
    v.len()
}

fn main() {
    let v = vec![(1u8, 2u8)];
    println!("{}", take(v));
}
