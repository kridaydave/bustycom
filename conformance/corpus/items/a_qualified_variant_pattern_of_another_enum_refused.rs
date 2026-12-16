// kind = "error"
// code = "E0308"
//
// The other direction of `qualified_variant_path_in_a_pattern.rs`: accepting a
// variant path with more than two segments must not turn into accepting a path whose
// qualifier names a different enum. Both enums here declare an `A(u8)`, so a build that
// matched on the variant's name alone would compile this and print `1`; rustc refuses
// it with `E0308 mismatched types` — expected `E1`, found `E2` — and so does this one.
//
// The check that answers this is the qualifier's own resolution, which is why the
// "more than two segments" guard could go: the qualifier was already resolved to the
// scrutinee's enum (or refused as a mismatch) before the segment count was looked at.
// ---
mod m {
    pub mod n {
        pub enum E1 {
            A(u8),
        }
        pub enum E2 {
            A(u8),
        }
    }
}

fn main() {
    let v = m::n::E1::A(1);
    match v {
        m::n::E2::A(x) => println!("{}", x),
    }
}
