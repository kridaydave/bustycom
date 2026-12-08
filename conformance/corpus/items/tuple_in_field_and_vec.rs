// kind = "pass"
// stdout = "5 6 9\n3 4 2\n"
// exit = 0
//
// A tuple stored in a struct field and in a `Vec`: a tuple element in a vector
// is pushed and read back by position, and a field's own tuple is read the way
// `holder.parts.0` says. The layout itself — `(u128, u64)` at size 32 and
// alignment 16, so a `u128` field and a `[u8; 16]` agree — is pinned by
// `busty-store`'s own `tuple_layout` test, because this build has no turbofish
// for `size_of::<T>()` yet.
// ---
struct Holder {
    parts: (u128, u64),
    tag: u8,
}

fn main() {
    let holder = Holder { parts: (5u128, 6u64), tag: 9 };
    println!("{} {} {}", holder.parts.0, holder.parts.1, holder.tag);
    let mut pairs: Vec<(u128, u64)> = Vec::new();
    pairs.push((1u128, 2u64));
    pairs.push((3u128, 4u64));
    println!("{} {} {}", pairs[1].0, pairs[1].1, pairs.len());
}
