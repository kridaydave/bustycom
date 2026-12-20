// kind = "error"
// code = "E0308"
//
// The negative half of a constructor field's coercion: the value is a slice's
// view of the vector only when the elements are the field's. `Wide(&v)` at a
// `&[u16]` field over a `Vec<u8>` is rustc's `E0308`, and it has to stay one —
// a build that coerced any vector into any slice would print `5` here from a
// pair whose length word was read at the wrong stride.
//
// The positive half is `conformance/corpus/expr/constructor_field_coerces_to_the_declared_type.rs`.
// ---
struct Wide<'a>(&'a [u16]);

fn main() {
    let v: Vec<u8> = vec![5u8];
    let w = Wide(&v);
    println!("{}", w.0[0]);
}
