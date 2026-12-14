// kind = "pass"
// stdout = "8\n"
// exit = 0
// ---
// The other direction of `cfg!` in a constant: the predicate holds here, and the
// length it picks is the one only the `true` arm has. `cfg_bang_const_in_array_length.rs`
// pins the `false` arm — a fold that always answered `true` breaks there, a fold
// that always answered `false` breaks here, and neither case can pass by accident
// of the other's shape.
//
// `unix` holds on every host this build runs on, and it is the predicate the
// build's own cfg table carries, so the answer is not a guess about a key the
// table does not have. The zero-length arm is the one that does not fit the
// literal below: a fold answering `false` asks for `[u64; 0]` and refuses the
// eight-element initialiser.
struct S;

impl S {
    const WIDE: bool = cfg!(unix);
    const N: usize = 4;
}

struct Rows {
    d: [u64; if S::WIDE { S::N * 2 } else { 0 }],
}

fn main() {
    let rows = Rows { d: [7u64; 8] };
    println!("{}", rows.d.len());
}
