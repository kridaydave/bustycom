// kind = "error"
// code = "BUSTY002"
// rustc_code = "none"
// notes = "rustc refuses with `the `repr(C)` attribute cannot be used on pattern fields` and no code; this build refuses with BUSTY002 and names the attribute, so neither compiles the program and neither miscompiles it"
//
// A `#[cfg]` is the only attribute a pattern field acts on: it decides whether the
// field exists. This is the row that stops that judgement from becoming a licence for
// every attribute — an attribute that is not a lint level is refused by its own name
// rather than dropped as if it were not written, which is what this build did while it
// read no attributes on a pattern field at all.
//
// The other half of the same rule is `cfg_on_a_struct_pattern_field.rs`, where a lint
// level on a field is inert and the `#[cfg]` beside it is judged.
// ---
struct Literal {
    repr: u32,
}

fn main() {
    let literal = Literal { repr: 1 };
    match literal {
        Literal { #[repr(C)] repr } => println!("{}", repr),
    }
}
