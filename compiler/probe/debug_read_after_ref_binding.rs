// A `match` that binds a field by reference, then reads that field again: rustc
// keeps the place, so every read after the arm is legal and this prints `xy`,
// `Some("xy")`, `true`.
//
// WAS A DIVERGENCE until 16 Dec (`#1158`), found by BUST-227 at `a5c717c8`
// (#1154). The build refused it with `E0382 use of moved value: h.opt`, and the
// reduction named the read that took the place away — not the arm:
//
//   - the same program over a plain local compiled, so it was the *projected*
//     place that lost its bookkeeping and not the `ref` binding;
//   - `{:?}` of the place left a move mark on it: one `{:?}` with nothing after
//     it compiled, `{:?}` then `{:?}` refused, `.is_some()` then `{:?}`
//     compiled. A method call on the place read it; the formatter took it.
//
// The rest of the program is the same finding in the shapes the first reduction
// had not reached, each of them a refusal before the fix: `{}` and `{:?}` of a
// field that owns a buffer, `match h.opt { Some(_) => … }` and
// `if let Some(_)` over one — a pattern that binds no name takes nothing out of
// the place — and a `match` whose arm binds nothing at all.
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
