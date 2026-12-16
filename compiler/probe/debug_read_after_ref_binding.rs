// A `match` that binds a field by reference, then reads that field again, and the
// shapes beside it: rustc keeps the place, so every read after the arm is legal and
// this prints `xy`, `Some("xy")`, `true`.
//
// WAS A DIVERGENCE for part of 16 Dec, found by BUST-227 at `a5c717c8` (#1154). The
// build refused it with `E0382 use of moved value: h.opt`, and the reduction named the
// read that took the place away — not the arm:
//
//   - the same program over a plain local compiled, so it was the *projected*
//     place that lost its bookkeeping and not the `ref` binding;
//   - `{:?}` of the place left a move mark on it: one `{:?}` with nothing after
//     it compiled, `{:?}` then `{:?}` refused, `.is_some()` then `{:?}`
//     compiled. A method call on the place read it; the formatter took it.
//
// Two halves, two fixes, kept here as one regression guard because a re-break comes
// back through the reduction rather than through the whole idiom:
//
//   - `println!("{}", h.text)` — a formatting argument is a borrow — is #1159's
//     `field_read_twice.rs` and its row `conformance/corpus/fmt/field_argument_read_twice.rs`;
//   - the rest of this program is the same finding in the shapes that reduction did not
//     reach: `{}` and `{:?}` of a field that owns a buffer, `match h.opt { Some(_) => …
//     }` and `if let Some(_)` over one — a pattern that binds no name takes nothing out
//     of the place — and a `match` whose arm binds nothing at all.
//
// It widened from #1153, which removed a `BUSTY002` refusal on this shape ("a `ref`
// binding of a `Some` payload") and left the path-mark bookkeeping one read short. A
// named refusal was loud and this one was quiet, which is why it is a probe program and
// not a row: a row is answered by deleting it, a divergence here is answered by fixing
// the compiler.
struct Holder {
    opt: Option<String>,
    text: String,
}

fn main() {
    let h = Holder {
        opt: Some(String::from("xy")),
        text: String::from("ab"),
    };
    match h.opt {
        Some(ref v) => println!("{}", v),
        None => println!("none"),
    }
    println!("{:?}", h.opt);
    println!("{}", h.opt.is_some());
    println!("{:?}", h.opt);
    println!("{}", h.text);
    println!("{:?}", h.text);
    println!("{}", h.text.len());

    let mut seen = 0;
    match h.opt {
        Some(_) => seen += 1,
        None => {}
    }
    if let Some(_) = h.opt {
        seen += 1;
    }
    println!("{} {:?}", seen, h.opt);

    let opt = Some(String::from("xy"));
    match opt {
        _ => seen += 1,
    }
    println!("{} {:?}", seen, opt);
}
