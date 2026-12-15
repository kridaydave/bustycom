// kind = "pass"
// stdout = "8\n"
// exit = 0
//
// The other direction of `cfg!` written in a *type*: the predicate holds here, and
// the length it picks is the one only the `true` arm has.
// `items/cfg_bang_in_field_array_len_refused.rs` pins the `false` arm in the same
// position — a fold that always answered `true` fails there, a fold that always
// answered `false` fails here, and neither case can pass by accident of the
// other's shape.
//
// `unix` holds on every host this build runs on, and it is a key the build's own
// cfg table carries, so the answer is not a guess about a name the table lacks.
// The zero-length arm is the one that does not fit the eight-element initialiser
// below, and the length is arithmetic over a constant rather than a literal.
// ---
struct S;

impl S {
    const N: usize = 4;
}

struct Rows {
    d: [u64; if cfg!(unix) { S::N * 2 } else { 0 }],
}

fn main() {
    let rows = Rows { d: [7u64; 8] };
    println!("{}", rows.d.len());
}
