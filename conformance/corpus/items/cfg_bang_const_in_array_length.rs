// kind = "pass"
// stdout = "8\n"
// exit = 0
// ---
// `cfg!` folds to a `bool` where a constant's value is read, not only in a body:
// `COMPRESS` has no value until the invocation is expanded, so the array length
// that picks a branch from it is not foldable and the struct refuses. That is
// `zmij`'s shape — `const COMPRESS: bool = cfg!(opt_level = "s");` and
// `[u64; if Self::COMPRESS { 0 } else { Self::NUM_POW10S * 2 }]`, four walls from
// one constant that never folded.
//
// The predicate is `any()`, which is false on every host, and the other constant
// is written out so the length is arithmetic over two constants rather than a
// literal: a build that folded the invocation to `true` would ask for a
// zero-length array and the sixteen-element literal below would not fit it.
struct S;

impl S {
    const COMPRESS: bool = cfg!(any());
    const N: usize = 4;
}

struct Rows {
    d: [u64; if S::COMPRESS { 0 } else { S::N * 2 }],
}

fn main() {
    let rows = Rows { d: [7u64; 8] };
    println!("{}", rows.d.len());
}
