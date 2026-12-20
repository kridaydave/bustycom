// kind = "error"
// code = "E0716"
//
// The other side of `vec/iter_over_a_field_through_a_reference.rs`: a chain over a
// sequence that really is a temporary of its own block, handing an address out of
// it. `vec![7u8].iter()` hands `&u8`, so the collection built from it holds
// addresses into a buffer the statement frees, and rustc refuses the program as
// E0716 at the temporary.
//
// This build narrowed its chain refusal to "the storage is this block's" and not
// deleted it: the source here owns its buffer, so the refusal stands, with rustc's
// own code. The bound iterator is the same fact written one line apart.
// ---
fn main() {
    let mut gathered = vec![7u8].iter().collect::<Vec<_>>();
    gathered.push(&9u8);
    println!("{:?}", gathered);
}
