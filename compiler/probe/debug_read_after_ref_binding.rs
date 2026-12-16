// A `match` that binds a field by reference, then reads that field twice: rustc keeps
// the place, so every read after the arm is legal and this prints `xy`, `Some("xy")`,
// `true`.
//
// KNOWN DIVERGENCE, found by BUST-227 on 16 Dec at `a5c717c8` (#1154). This build
// refuses it with E0382, "use of moved value: `h.opt`", and the reduction is narrower
// than the idiom:
//
//   - the same program over a plain local (`let text = Some(..)`) compiles, so it is
//     the *projected* place that loses its bookkeeping and not the binding;
//   - `{:?}` of the field is what leaves a move mark on it: one `{:?}` with nothing
//     after it compiles, `{:?}` then `{:?}` refuses, `{:?}` then `.is_some()` refuses,
//     and `.is_some()` then `{:?}` compiles. The mark is left by the Debug read and
//     taken by whatever reads the place next.
//
// It widens from #1153, which removed a `BUSTY002` refusal on this shape ("a `ref`
// binding of a `Some` payload") and left the path-mark bookkeeping one read short. A
// named refusal was loud; this one is quiet, which is why it is a probe program and not
// a row: a row is answered by deleting it, a divergence here is answered by fixing the
// compiler.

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
