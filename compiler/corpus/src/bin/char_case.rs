// `char::to_lowercase`/`to_uppercase` answer the mapped scalar here (the
// multi-scalar expansions `conformance/corpus/fmt/char_case_expand.rs` pins;
// a letter outside the floor's blocks still comes back unchanged, which the
// corpus page names), `char::from_u32` answers `Some` inside the scalar
// range and `None` in the surrogate gap, and a `_` inside a tuple pattern
// binds nothing — the payload slot beside it is synthetic, not a second
// binding of the empty name.
fn main() {
    println!("{}", 'A'.to_lowercase());
    println!("{}", 'a'.to_uppercase());
    println!("{}", 'À'.to_lowercase());
    println!("{}", 'à'.to_uppercase());
    println!("{}", 'Σ'.to_lowercase());
    println!("{}", 'ς'.to_uppercase());
    println!("{}", char::from_u32(0x3A3).unwrap());
    println!("{}", char::from_u32(0xD800).is_none());
    let mut it = "ab".char_indices();
    if let Some((_, c)) = it.next() {
        println!("{}", c);
    }
    if let Some((i, _)) = it.next() {
        println!("{}", i);
    }
}
