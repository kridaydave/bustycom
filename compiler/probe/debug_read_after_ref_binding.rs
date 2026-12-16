// A `match` that binds a field by reference, then reads that field twice: rustc keeps
// the place, so every read after the arm is legal and this prints `xy`, `Some("xy")`,
// `true`.
//
// GREEN SINCE #1159 (`field_read_twice.rs` is its four-line neighbour and
// `conformance/corpus/fmt/field_argument_read_twice.rs` its row), and kept as a
// regression guard: the shape was a live `E0382` for part of one day, found by BUST-227
// at `a5c717c8` (#1154) and fixed by a `println!` argument no longer cutting the field
// it reads.
//
// The reduction is worth keeping because it is narrower than the idiom, and a re-break
// would come back through it rather than through the whole program:
//
//   - the same program over a plain local (`let text = Some(..)`) compiles, so it is
//     the *projected* place that loses its bookkeeping and not the binding;
//   - `{:?}` of the field is what leaves a move mark on it: one `{:?}` with nothing
//     after it compiles, `{:?}` then `{:?}` refuses, `{:?}` then `.is_some()` refuses,
//     and `.is_some()` then `{:?}` compiles. The mark is left by the Debug read and
//     taken by whatever reads the place next.
//
// It widened from #1153, which removed a `BUSTY002` refusal on this shape ("a `ref`
// binding of a `Some` payload") and left the path-mark bookkeeping one read short. A
// named refusal was loud and this one was quiet, which is why it is a probe program and
// not a row: a row is answered by deleting it, a divergence here is answered by fixing
// the compiler.

struct Holder {
    opt: Option<String>,
}

fn main() {
    let h = Holder {
        opt: Some(String::from("xy")),
    };
    match h.opt {
        Some(ref v) => println!("{}", v),
        None => println!("none"),
    }
    println!("{:?}", h.opt);
    println!("{}", h.opt.is_some());
}
